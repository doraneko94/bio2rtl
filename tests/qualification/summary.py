"""Generate readable tables from recorded measurements; keep every frozen image in the denominator."""
import argparse
from pathlib import Path
from records import OLD, model, unseen, read, write, select

def generate(q,out):
    before=read(out/"baseline.json"); first=read(out/"unseen-first.json"); final=read(out/"results.json")
    tests=read(out/"filter-proofs.json")
    def row(*items):
        return "| "+" | ".join(map(str,items))+" |"
    def header(*items):
        return [row(*items), row(*(["---"]*len(items)))]
    def st(x):return (x or {}).get("status","NOT_TESTED")
    def pins(r):return sum((r.get("independent_pins") or {}).get("devices",{}).values())
    def mcu(r):
        return sum(v["status"] in ("CONDITIONAL","DESIGN_CANDIDATE") for v in r["selection"]["mcu"].values())
    def timing(r):
        if r.get("timed_deploy") or st(r.get("aig_composition"))=="PASS":return "PASS（標準起動）"
        if st(r.get("initialized"))=="PASS":return "PASS（初期化後）"
        if r.get("aig_composition"):return st(r["aig_composition"])
        return st(r.get("direct_composition")) if r.get("direct_composition") else st(r.get("initialized"))
    def board(r):
        b=r.get("board") or {}
        if b.get("bit_sha256") and b["fmax"] and all(
            clk["achieved"] >= clk["constraint"] == 25 for clk in b["fmax"].values()
        ):
            return b["utilization"],b["fmax"],"組合せ"
        sh=r.get("shared") or {}
        if st(sh.get("fpga"))=="PASS":return sh["resources"],sh["fmax_mhz"],"共有"
        return {},{},st(r.get("regenerated",{}).get("mapped_fpga"))
    lines=["# 31イメージの最終評価","",
    "公式APBの列は連続した既定の刺激列。分割した全組合せ試験は別欄に記録した。各機能の未実施、未対応、打切りは個別のJSONに残した。全31本が同じ32 GPIO以内の機械語から出発する。実機は全行NOT_TESTED。","","## 機能と検証",""]
    lines+=header("対象","バイト","サンプル2シード","公式APB連続","更新式全体SAT","時間等価","番号付きIC数¹","MCU候補/5","Xschem再出力・端子")
    for n,r in final.items():
        test=r.get("regenerated",{}); finite=[st(test.get("samples_"+str(seed))) for seed in (20261213,20261214)]
        xs=r["xschem"]; exported=st(xs.get("compare"))
        lines.append(row(n,r["bytes"],finite[0] if finite[0]==finite[1] else "/".join(finite),st(r["run"]["official"]),st(test.get("induction")),timing(r),pins(r),mcu(r),exported))
    lines+=["","¹ 今回追加した端子割り当てで検証した全体構成の数値はパッケージ数。0の場合にも部分割り当て・MCU設計案は結果JSONにある。厳密な実時間性能はUNKNOWN。","",
        "## 実際に生成した回路",""]
    lines+=header("対象","ULX3S方式","COMB","FF","BRAM/DSP","Fmax MHz","ASIC方式","TR-1umセル","面積 µm²")
    for n,r in final.items():
        res,f,kind=board(r); asic=r.get("mapped") or r.get("mapped_shared") or {}
        mhz=min((c["achieved"] for c in f.values()),default=None)
        lines.append(row(n,kind,res.get("TRELLIS_COMB","—"),res.get("TRELLIS_FF","—"),
            str(res.get("DP16KD","—"))+"/"+str(res.get("MULT18X18D","—")),f"{mhz:.2f}" if mhz else "—",
            "組合せ" if r.get("mapped") else "共有" if asic else "未確定",asic.get("total_cells","—"),asic.get("area_um2","—")))
    lines+=["","配置制約は25 MHz。Fmaxは配線後の見積り。1回の入力処理には設定されたQuantum周期が必要となる。組合せ版が打ち切られたフィルタは共有版の実測値を掲載した。","",
        "## 値域縮約と物理資源",""]
    lines+=header("対象","計数等の状態幅¹（前→後）","COMB（前→後）","FF（前→後）","簡約版ASICセル（前→後）","簡約版ASIC面積 µm²（前→後）")
    for n in ["programmable_reload_timer","reload_timer_12bit","reload_timer_6bit","variable_limit_timer_10bit",
        "rare_escape_counter","majority_history_7","rolling_population_9","reload_timer_4bit_alt","rolling_population_6"]:
        a=(before|first)[n];b=final[n]
        def entry(v):return [s["retained_bits"] for s in v["selection"]["state"] if s["role"]=="internal"][-1]
        def metric(v,k):return board(v)[0].get(k,"—")
        def area(g):
            return read(q/g/n/"result.json",{}).get("mapped",{})
        a0=area("storage-base");a1=area("storage-final")
        lines.append(row(n,f"{entry(a)} → {entry(b)}",f"{metric(a,'TRELLIS_COMB')} → {metric(b,'TRELLIS_COMB')}",
            f"{metric(a,'TRELLIS_FF')} → {metric(b,'TRELLIS_FF')}",f"{a0.get('total_cells','—')} → {a1.get('total_cells','—')}",
            f"{a0.get('area_um2','—')} → {a1.get('area_um2','—')}"))
    lines+=["","¹ 状態幅とFPGA資源の前値は既存・開発入力では基準コミット、追加4入力では初回評価を使用した。ASICの前値は全行で同一の基準コンパイラによる `word_implementation=\"simplified\"`。公開レジスタ、エッジ履歴、同期器を含む回路全体のFFは計数幅と分けた。","",
        "## 追加4入力の初回",""]
    lines+=header("入力","初回の内部保持幅（レジスタ順）","初回の更新式SAT","初回の接続済みIC","最終更新式SAT","最終IC")
    for n,a in first.items():
        r=final[n]
        lines.append(row(n,", ".join(str(x["retained_bits"]) for x in a["selection"]["state"] if x["role"]=="internal"),
            st(a["run"].get("induction")),sum(sum(c["devices"].values()) for c in a["selection"]["specialist_transfers"]),
            st(r["regenerated"].get("induction")),pins(r)))
    (out/"matrix.md").write_text("\n".join(lines)+"\n")
    lines=["# 2レーンフィルタの証明と資源","",
        "全て25 MHz。短版はQ=512で48,828.125サンプル/秒、長版はQ=16,384で約1,525.88サンプル/秒。"
        "各行の期限は機械語とその分周設定に結び付いた安全側の十分値。",""]
    lines+=header("入力","CPU安全周期","共有受付間隔","Q","最終L1/L2/L3/L4","合成証明 秒","最大RSS KiB","SAT実行数¹","最大変数","最大節")
    for n,r in tests.items():
        a=r["aig"]; logged=a["obligations"]; result=a["run"]; deadline=result["deadline"]
        lines.append(row(n,deadline["safe_cpu_period"],deadline["hardware_minimum_spacing"],deadline["period"],
            "/".join(result["levels"].values()),result["seconds"],result["peak_kib"],sum(k["sat_queries"] for k in logged.values()),
            max(k["largest_variables"] for k in logged.values()),max(k["largest_clauses"] for k in logged.values())))
    lines+=["","¹ SATログに変数数・節数のある求解を数えた。各入力で制御条件の全4場合を退役と共有ワード更新の双方で比較し、15件の演算器・経路・遷移のバインディング義務を検査した。入口ログには標準起動と、任意の初期CPU・RAMを許した強い仮説の個別試験を含む。最大値は入口検査を含む。",""]
    lines+=header("入力","共有演算段","一時ワード","サンプル共有Fmax MHz","時間共有COMB/FF","時間共有BRAM/DSP","時間共有Fmax MHz","時間共有TR-1umセル","時間共有面積 µm²")
    for n,r in tests.items():
        sample=final[n]["shared"]; clock=sample["schedule"]; deploy=final[n].get("timed_board",{})
        mapped=r["aig"]["completion"]; use=deploy.get("utilization",{})
        def mhz(row):
            return min((v["achieved"] for v in row.values()),default=0)
        lines.append(row(n,clock["operator_clocks"],clock["temporary_words"],f"{mhz(sample['fmax_mhz']):.2f}",
            str(use.get("TRELLIS_COMB","—"))+"/"+str(use.get("TRELLIS_FF","—")),
            str(use.get("DP16KD","—"))+"/"+str(use.get("MULT18X18D","—")),
            f"{mhz(deploy['fmax']):.2f}" if deploy.get("bit_sha256") else "NOT_TESTED",mapped["cells"],mapped["area_um2"]))
    lines+=["","同じQで基準チェッカーの短版2件を各600秒実行してTIMEOUT。改修後の同じ組合せ・同じ600秒予算では旧短版95.39秒、新短版95.02秒で完了した。長版の基準マッピングは180秒で打切り。以前の単一SATによる全体帰納は今回も4件TIMEOUT。共有版では退役カットの前提を先に証明し、スケジュール・物理回路・端子・標準起動を接続した。個別の時間とSAT規模は[証明記録](filter-proofs.json)に掲載した。"]
    (out/"filters.md").write_text("\n".join(lines)+"\n")
    evidence=dict(program_and_electrical=read(q/"faults/results.json"),existing_signed_and_state_faults=read(q/"reg/mutants/results.json"),
        budget_and_dma=read(q/"reg/resource/results.json"),direction_and_live_slot=read(q/"resource-mutants/results.json"),
        shared_schedule=read(q/"reg/regenerated-schedule-negative/result.json"),
        release_compiler=read(q/"compiled-release/checked.json"),
        unsettled_pin_trials={p.parent.name:read(p) for p in (q/"pin-spec").glob("*/check.json") if read(p)["status"]!="PASS"},
        old_alarm_official={p.parent.name:read(p) for p in (q/"old-alarm").glob("*/result.json")})
    write(out/"counterexamples/checks.json",evidence)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for k in ("q","out"):p.add_argument(k,type=Path)
    generate(**vars(p.parse_args()))
