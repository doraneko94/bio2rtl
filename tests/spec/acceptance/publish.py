"""Collect portable measured results. Run after screen.py, observe.py, targets.py and the proof replay."""
import argparse
import ast
import json
from pathlib import Path

from screen import extract

PURPOSE = {
    "batch_meter": "有効時の16ビット積算・優先クリア", "position": "方向付き12ビット位置計数",
    "dose_remaining": "外部ロードとゼロ停止の残量計数", "pulse_peak": "パルス幅の最大値保持",
    "interval_alarm": "パルス間隔の飽和計時と結果保持", "serializer": "16ビット並列ロードと直列送信",
    "delimiter": "7サンプルの区切りパターン検出", "contacts": "連続5サンプルによる接点判定",
    "window_trip": "2組のしきい値によるトリップ保持", "watchdog": "再始動可能な23サンプル監視",
    "lane_interlock": "2入力の優先権と相互排他", "mixer": "194段の32ビット帰還演算・下位16ビット公開",
    "alarm_reserve": "二重検出の履歴保持と確認解除",
    "parity_reserve": "4入力の奇数パリティ", "activity_reserve": "入力変化後の5サンプル表示",
}


def read(path):
    return json.loads(path.read_bytes())


def save(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def product_list(items):
    return " / ".join(" + ".join(f"{part}×{n}" for part,n in cfg["devices"].items()) for cfg in items)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    p.add_argument("dest", type=Path)
    args = p.parse_args()
    run, dest = args.run, args.dest
    dest.mkdir(parents=True, exist_ok=True)
    historical = {}
    for stage in ("baseline", "initial"):
        historical[stage] = {
            k: {f: v[f] for f in ("sha256", "features", "specialist_ics", "substitutions", "seconds", "peak_kib")}
            for k,v in read(run/stage/"selection.json").items()
        }
    historical["apb_with_debug_polling"] = {}
    for line in (run/"apb-with-poll.log").read_text().splitlines():
        name, obs = line.split(" ", 1)
        historical["apb_with_debug_polling"][name] = ast.literal_eval(obs)
    save(dest/"first-runs.json", historical)
    results = {}
    table = ["# 入力別の独立試験", "",
        "保持は回復した内部状態の可変ビット数。専用IC列は先頭の部分配置案。全体での動作を確認した製品は各行のJSONで区別する。MCU欄は条件付き実装案のみ。全製品の資源、未確認条件、処理速度の根拠は [結果JSON](results.json) に収録した。", "",
        "| 入力と固定仕様 | バイト | 保持bit | GPIO数 | 抽出した機能・部分式の例 | 専用IC部分案 | 条件付きMCU | ULX3S COMB/FF・Fmax MHz | TR-1um セル・面積 µm² |",
        "|---|---:|---:|---:|---|---|---|---|---|"]
    perf = ["| 入力 | CLI 秒 / MiB | 中間値ピーク B（RP2040モデル） | 推定上限 sample/s（同モデル） | FPGA合成・配置配線・pack 秒 | TR-1um 秒 |",
            "|---|---:|---:|---:|---|---:|"]
    for cohort in ("final12","reserves-final"):
        for name, selection in read(run/cohort/"selection.json").items():
            target = run/"targets"/name
            fpga, logic = read(target/"fpga.json"), read(target/"logic.json")
            proof = target/"tr1um"/"sampled_proof.json"
            mapfile = target/"tr1um"/"stage7_declarative_mapper_report.json"
            formal = (run/cohort/name/"qualification.log").read_text()
            qualification = "PASS" if formal.strip().endswith(" PASS") else "TIMEOUT" if ("Timeout" in formal or "timed out" in formal) else "UNKNOWN"
            if "non-zero status 124" in (run/cohort/name/"proof.time").read_text():
                qualification = "TIMEOUT"
            m = read(mapfile) if mapfile.exists() else {}
            rp = selection["mcu"]["RP2040"]
            results[name] = dict(purpose=PURPOSE[name], selection=selection, official_apb=read(run/"images"/name/"apb-result.json"),
                generated_rtl=logic["sample_rtl"], initialized_functional_graph=qualification,
                fpga=fpga, tr1um=logic["tr1um"], deploy=logic["deploy"], mapped=m)
            if proof.exists():
                evidence=read(proof)
                results[name]["mapped_proof"]={k:evidence[k] for k in ("status","scope","official_bio","stored_bits","period_clocks","mapped_verilog_sha256")}
            r = selection["requirements"]
            cuts = selection["cuts"]
            show = [f"{c['kind']}({c['bits']})" for c in cuts if c['bits'] and c['kind'] not in ('both','either','logic_table')]
            if not show:
                show = [str(c["kind"]) for c in cuts[:3]] or list(r["operations"])[:5]
            parts = product_list(selection["specialist_ics"][:1]) or "なし"
            mcus = ", ".join(p for p,x in selection["mcu"].items() if x["status"]=="CONDITIONAL")
            dev = fpga.get("resources",{})
            route = next(iter(fpga.get("fmax",{}).values()), {})
            fp = f"{dev['TRELLIS_COMB']}/{dev['TRELLIS_FF']}・{route['achieved']:.1f}" if route else "未達"
            mp = f"{m['total_cells']}・{m['area_um2']:,.2f}" if m else logic["tr1um"]["status"]
            src = "../../tests/spec/acceptance/listings/" + name + ".dis"
            table.append(f"| [{name}]({src}) {PURPOSE[name]} | {r['bio_image_bytes']} | {r['internal_state_bits']} | {r['known_gpio_count']} | {', '.join(show[:3])} | {parts} | {mcus} | {fp} | {mp} |")
            stamps = " / ".join(str(fpga[s]["seconds"]) for s in ("synth","route","pack") if s in fpga)
            perf.append(f"| {name} | {selection['seconds']:.2f} / {selection['peak_kib']/1024:.1f} | {rp.get('word_schedule_peak_temp_bytes','—')} | {rp.get('sample_ceiling_hz','—')} | {stamps} | {logic['tr1um']['seconds']:.2f} |")
    table += ["", "末尾の3入力は予備試験。固定12本の分母には含めない。Fmaxは25 MHz制約での配置配線の推定値。試験は全対象で初期化後のサンプルを整列し、端子の値と出力許可の両方を観測した。", "",
               "## 時間・メモリ", "", *perf, "", "時間とRSSは各プロセスの観測値で、OSキャッシュと他のジョブの影響を受ける。FPGA各段階のピークRSSもJSONに記載した。"]
    save(dest/"results.json",results)
    (dest/"inputs.md").write_text("\n".join(table)+"\n")
    save(dest/"errata-replay.json",{p.parent.name:extract(read(p)) for p in sorted((run/"repaired").glob("*/report.json"))})


if __name__ == "__main__":
    main()
