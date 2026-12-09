//! Compact device comparison followed by optional evidence from the same JSON report.
use super::*;
use std::fmt::Write;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn value(v: &Value) -> String {
    match v {
        Value::Null => "Unknown".into(),
        Value::String(s) => escape(s),
        _ => escape(&v.to_string()),
    }
}

const COLUMNS: &[(&str, &str)] = &[
    ("Signal pins", "信号端子"),
    ("Direction-controlled GPIO", "方向切替GPIO"),
    ("I/O supply", "I/O電源"),
    ("Bus rate", "バス速度"),
    ("End-to-end response", "応答期限"),
    ("divide_by", "分周比"),
    ("address_7bit", "I²Cアドレス"),
];

fn compact_value(metric: &str, v: &Value) -> String {
    if v.is_null() {
        return "未確認".into();
    }
    if let Some(values) = v.as_array() {
        if values.is_empty() {
            return "なし".into();
        }
        let first = compact_value(metric, &values[0]);
        let last = compact_value(metric, values.last().unwrap());
        if metric == "I/O supply"
            || (metric == "address_7bit"
                && values.windows(2).all(|p| {
                    p[0].as_u64()
                        .and_then(|n| n.checked_add(1))
                        .is_some_and(|n| p[1].as_u64() == Some(n))
                }))
        {
            return if first == last {
                first
            } else {
                format!("{first}–{last}")
            };
        }
        return values
            .iter()
            .map(|v| compact_value(metric, v))
            .collect::<Vec<_>>()
            .join(", ");
    }
    if (metric == "address_7bit" || metric.ends_with("_register"))
        && let Some(n) = v.as_u64()
    {
        return format!("0x{n:02X}");
    }
    match v.as_str() {
        Some("binary-divider") => "分周器".into(),
        Some("i2c-gpio-expander") => "I²Cエキスパンダ".into(),
        Some("rising") => "立上り".into(),
        Some("falling") => "立下り".into(),
        _ => value(v),
    }
}

fn verdict(candidate: &Value) -> (&'static str, &'static str) {
    match candidate["screening"].as_str() {
        Some("QUALIFIED") => ("ok", "適合"),
        Some("CANDIDATE") => ("ok", "候補"),
        Some("EXCLUDED") => ("no", "除外"),
        _ => ("unknown", "要確認"),
    }
}

fn reason(c: &Value, checks: &[Value]) -> String {
    if let Some(check) = checks
        .iter()
        .find(|r| r["result"] == "CONFLICT" || r["result"] == "MISSED_BY_THIS_ROUTE")
    {
        let metric = check["metric"].as_str().unwrap_or("");
        let label = COLUMNS
            .iter()
            .find(|(key, _)| *key == metric)
            .map(|v| v.1)
            .unwrap_or(match metric {
                "Function" => "機能",
                "BIO instruction RAM" => "命令RAM",
                "active_edge" => "計数エッジ",
                "address_7bit" => "I²Cアドレス",
                _ => metric,
            });
        let required = compact_value(metric, &check["required_or_used"]);
        let capacity = compact_value(metric, &check["capability"]);
        return format!("{}　必要 {required} / 仕様 {capacity}", escape(label));
    }
    if c["status"] == "CONFIRMED" {
        return "指定条件で実機・端子を検証済み".into();
    }
    if c["hardware_observation"]["functional_result"] == "FAIL" {
        return "実機試験で不一致".into();
    }
    if c["status"] == "UNDETERMINED" {
        return "仕様・検証データ不足".into();
    }
    if checks
        .iter()
        .any(|x| x["metric"] == "End-to-end response" && x["result"] == "UNKNOWN")
    {
        return "応答時間が未測定".into();
    }
    if c["screening"] == "NEEDS_DATA"
        && let Some(check) = checks.iter().find(|r| r["result"] == "UNKNOWN")
    {
        let key = text(&check["metric"]).unwrap_or("");
        let label = COLUMNS.iter().find(|m| m.0 == key).map_or(key, |m| m.1);
        return format!("{}の仕様が未確認", escape(label));
    }
    if c["hardware_observation"]["functional_result"] == "PASS" {
        return "実機機能確認済み・端子限界は未測定".into();
    }
    match c["class"].as_str() {
        Some("MCU" | "MCU-PIO") => "ソフト実装・応答時間の確認が必要".into(),
        Some("BIO") => {
            if let Some(r) = checks
                .iter()
                .find(|c| c["metric"] == "BIO instruction RAM" && c["result"] == "WITHIN_LIMIT")
            {
                format!(
                    "命令RAM {} / {} B・端子条件を要確認",
                    r["required_or_used"], r["capability"]
                )
            } else {
                "BIOで直接実行・端子条件を要確認".into()
            }
        }
        Some("FPGA") if c["implementation_stage"] == "PLACED_ROUTED" => {
            "配置配線済み・実機条件を要確認".into()
        }
        Some("FPGA") => "対象型番での実装を要確認".into(),
        Some("ASIC process") => {
            let count = checks
                .iter()
                .find(|c| c["metric"] == "Mapped core cells")
                .and_then(|c| c["required_or_used"].as_u64());
            count.map_or_else(
                || "ASIC設計・製造が必要".into(),
                |n| format!("コア {n} セル・製造と実測が必要"),
            )
        }
        _ => "実装条件を要確認".into(),
    }
}

fn checks_table(c: &Value, checks: &[Value]) -> Result<String> {
    let mut rows = format!(
        "<li><details><summary>{} · {}</summary><table><tr><th>Criterion</th><th>Required or used</th><th>Rule</th><th>Candidate value</th><th>Result</th></tr>",
        escape(text(&c["part"])?),
        value(&c["status"])
    );
    for check in checks {
        if check["unit"] == "sites" && check["required_or_used"] == 0 {
            continue;
        }
        let unit = escape(text(&check["unit"])?);
        write!(
            rows,
            "<tr><th>{}</th><td>{} {unit}</td><td>{}</td><td>{} {unit}</td><td>{}</td></tr>",
            value(&check["metric"]),
            value(&check["required_or_used"]),
            value(&check["rule"]),
            value(&check["capability"]),
            value(&check["result"])
        )?;
    }
    write!(
        rows,
        "</table><p>{}</p></details></li>",
        value(&c["interface_fit"]["action"])
    )?;
    Ok(rows)
}

pub(super) fn html(out: &Path, r: &Value) -> Result<()> {
    let candidates = list(&r["candidates"])?;
    let spec = &r["specification"];
    let project = escape(text(&r["project"])?);
    let mut page = format!(
        r#"<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{project} · bio2spec</title><style>{}</style><main><header><span>bio2spec</span><h1>チップ置換評価</h1><p>{project}</p></header>"#,
        include_str!("report.css")
    );
    let product = &r["product_requirements"]["value"];
    let dffs = spec["tr1um"]["value"]["core"]["by_type"]["DFFR"]
        .as_u64()
        .unwrap_or(0);
    write!(page, "<section class=design><h2>BIO解析</h2><dl>")?;
    for (label, val) in [
        ("入力", &spec["input_count"]),
        ("出力", &spec["output_count"]),
        ("双方向", &spec["bidirectional_count"]),
    ] {
        write!(
            page,
            "<div><dt>{label}</dt><dd>{} <small>本</small></dd></div>",
            value(val)
        )?;
    }
    if let Some(bytes) = spec["firmware_bytes"]["value"].as_u64() {
        write!(
            page,
            "<div><dt>機械語</dt><dd>{bytes} <small>B</small></dd></div>"
        )?;
    }
    write!(
        page,
        "<div><dt>TR-1um 記憶素子</dt><dd>{dffs} <small>FF</small></dd></div></dl></section>"
    )?;
    if let Some(props) = product["properties"].as_object().filter(|p| !p.is_empty()) {
        page.push_str("<details class=contract><summary>製品要求");
        for (key, label) in [
            ("divide_by", "分周比"),
            ("active_edge", "計数エッジ"),
            ("address_7bit", "I²Cアドレス"),
        ] {
            if let Some(v) = props.get(key) {
                write!(page, "　{label} {}", compact_value(key, v))?;
            }
        }
        page.push_str("</summary><dl>");
        for (k, v) in props {
            write!(
                page,
                "<div><dt>{}</dt><dd>{}</dd></div>",
                escape(k),
                compact_value(k, v)
            )?;
        }
        page.push_str("</dl></details>");
    }
    let columns: Vec<_> = COLUMNS
        .iter()
        .filter_map(|(metric, label)| {
            let row = candidates
                .iter()
                .filter_map(|c| c["comparisons"].as_array())
                .flatten()
                .find(|r| r["metric"] == *metric)?;
            Some((*metric, *label, row))
        })
        .collect();
    write!(
        page,
        "<h2>候補一覧 <small>{}件</small></h2><div class=scroll><table id=candidates><thead><tr><th scope=col>型番</th><th scope=col>判定</th>",
        candidates.len()
    )?;
    for (metric, label, row) in &columns {
        let requirement = if *metric == "End-to-end response" {
            "期限"
        } else {
            "必要"
        };
        write!(
            page,
            "<th scope=col>{label}<small>{requirement} {} {}</small></th>",
            compact_value(metric, &row["required_or_used"]),
            match text(&row["unit"])? {
                "pins" => "本".into(),
                unit => escape(unit),
            }
        )?;
    }
    page.push_str("<th scope=col>判定の理由</th></tr></thead><tbody>");
    let mut sorted: Vec<_> = candidates.iter().collect();
    sorted.sort_by_key(|c| match c["screening"].as_str() {
        Some("QUALIFIED") => 0,
        Some("CANDIDATE") => 1,
        Some("NEEDS_DATA") => 2,
        _ => 3,
    });
    let mut details = String::new();
    for c in sorted {
        let checks = list(&c["comparisons"])?;
        let (class, label) = verdict(c);
        write!(
            page,
            "<tr><th scope=row>{}</th><td><strong class={class}>{label}</strong></td>",
            value(&c["part"])
        )?;
        for (metric, _, _) in &columns {
            let check = checks.iter().find(|r| r["metric"] == *metric);
            let Some(check) = check else {
                page.push_str("<td class=unknown>—</td>");
                continue;
            };
            let (mark, style) = match check["result"].as_str() {
                Some("WITHIN_LIMIT" | "MATCH") => ("✓", "ok"),
                Some("CONFLICT") => ("×", "no"),
                _ => ("?", "unknown"),
            };
            let limit = compact_value(metric, &check["capability"]);
            write!(page, "<td class=\"num {style}\">{mark} {limit}</td>")?;
        }
        write!(page, "<td>{}</td></tr>", reason(c, checks))?;
    }
    for c in candidates {
        details += &checks_table(c, list(&c["comparisons"])?)?;
    }
    page.push_str("</tbody></table></div><p class=key>候補＝比較条件を満足。適合＝製品条件まで検証済み。<br>✓ 条件内　× 不足・不一致　? 未確認　— 比較なし。端子数はパッケージ上限（専用端子を含む）。</p><details><summary>型番別の全比較値</summary><ul>");
    page += &details;
    page.push_str("</ul></details><details><summary>回路の生成・検証結果</summary>");
    for b in list(&r["boards"])? {
        write!(page, "<h3>{}</h3><dl>", value(&b["target"]))?;
        for (key, label) in [
            ("simulation", "シミュレーション"),
            ("formal", "RTL形式検証"),
            ("synthesis", "合成"),
            ("place_route", "配置配線"),
            ("timing", "タイミング解析"),
            ("bitstream", "ビットストリーム"),
            ("hardware", "特定bitの実機検査"),
        ] {
            write!(
                page,
                "<div><dt>{label}</dt><dd>{}</dd></div>",
                value(&b[key])
            )?;
        }
        if let Some(o) = b.get("hardware_observation") {
            write!(
                page,
                "<div><dt>実機報告</dt><dd>{} · {}</dd></div>",
                value(&o["record"]["result"]),
                value(&o["scope"])
            )?;
        }
        page.push_str("</dl>");
    }
    let reference = &r["archived_official"];
    let official = if reference["steady_128us"] == "PASS" {
        format!(
            "定常、射影モデル、128 µs条件 PASS / 起動 {}",
            value(&reference["startup"])
        )
    } else {
        value(&reference["status"])
    };
    write!(
        page,
        "<p>TR-1um {} · 公式BIO比較 {official} · 配置配線後の形式等価性 NOT_TESTED · 端子速度の限界 未測定</p></details><details><summary>JSON・出典</summary><pre>{}</pre></details></main></html>",
        value(&r["tr1um_equivalence"]["mapping"]["status"]),
        escape(&serde_json::to_string_pretty(r)?)
    )?;
    Ok(fs::write(out.join("report.html"), page)?)
}
