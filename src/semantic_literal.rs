//! Read the tuple, list, string and scalar literals emitted in feasible-transition predicate reports.
use crate::event_relation::quoted_name;
use serde_json::{Number, Value};
type Result<T> = std::result::Result<T, String>;
struct Reader<'a> {
    text: &'a str,
    controls: bool,
}
impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        self.text = self.text.trim_start();
        self.text.chars().next()
    }
    fn pop(&mut self) -> Result<char> {
        let c = self
            .text
            .chars()
            .next()
            .ok_or("truncated predicate literal")?;
        self.text = &self.text[c.len_utf8()..];
        Ok(c)
    }
    fn escape(&mut self, out: &mut String) -> Result<()> {
        let c = self.pop()?;
        let v = match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'a' => '\u{7}',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '\n' => return Ok(()),
            '\\' | '\'' | '"' => c,
            'x' | 'u' | 'U' => {
                let n = match c {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let mut v = 0u32;
                for _ in 0..n {
                    v = (v << 4)
                        | self
                            .pop()?
                            .to_digit(16)
                            .ok_or("invalid hexadecimal escape")?;
                }
                char::from_u32(v).ok_or("invalid Unicode escape")?
            }
            '0'..='7' => {
                let mut v = c.to_digit(8).unwrap();
                for _ in 0..2 {
                    if !self.text.chars().next().is_some_and(|v| v.is_digit(8)) {
                        break;
                    }
                    v = (v << 3) | self.pop()?.to_digit(8).unwrap();
                }
                char::from_u32(v).unwrap()
            }
            _ => {
                out.push('\\');
                c
            }
        };
        out.push(v);
        Ok(())
    }
    fn value(&mut self) -> Result<Value> {
        let c = self.peek().ok_or("missing predicate literal")?;
        if self.controls && self.text.starts_with("ControlExpr") {
            self.text = &self.text["ControlExpr".len()..];
            if self.peek() != Some('(') {
                return Err("invalid ControlExpr constructor".into());
            }
            self.pop()?;
            let mut fields = serde_json::Map::new();
            while self.peek() != Some(')') {
                let end = self
                    .text
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(self.text.len());
                let key = &self.text[..end];
                if !matches!(
                    key,
                    "kind"
                        | "value"
                        | "state_family"
                        | "control_state_name"
                        | "gpio_value"
                        | "operation"
                        | "args"
                        | "phi_inputs"
                        | "livein_name"
                ) {
                    return Err(format!("invalid ControlExpr field {key:?}"));
                }
                self.text = &self.text[end..];
                if self.peek() != Some('=') {
                    return Err("ControlExpr requires named fields".into());
                }
                self.pop()?;
                if fields.insert(key.into(), self.value()?).is_some() {
                    return Err(format!("duplicate ControlExpr field {key}"));
                }
                if self.peek() == Some(')') {
                    break;
                }
                if self.pop()? != ',' {
                    return Err("expected comma in ControlExpr".into());
                }
            }
            self.pop()?;
            if !fields.contains_key("kind") {
                return Err("missing ControlExpr kind".into());
            }
            return Ok(Value::Object(fields));
        }
        match c {
            '(' | '[' => {
                self.pop()?;
                let end = if c == '(' { ')' } else { ']' };
                let mut items = Vec::new();
                let mut comma = false;
                if self.peek() != Some(end) {
                    loop {
                        items.push(self.value()?);
                        if self.peek() == Some(end) {
                            break;
                        }
                        if self.pop()? != ',' {
                            return Err("expected comma between predicate operands".into());
                        }
                        comma = true;
                        if self.peek() == Some(end) {
                            break;
                        }
                    }
                }
                self.pop()?;
                if c == '(' && !comma && items.len() == 1 {
                    Ok(items.pop().unwrap())
                } else {
                    Ok(Value::Array(items))
                }
            }
            '\'' | '"' => {
                self.pop()?;
                let mut s = String::new();
                loop {
                    match self.pop()? {
                        q if q == c => break,
                        '\\' => self.escape(&mut s)?,
                        c => s.push(c),
                    }
                }
                Ok(Value::String(s))
            }
            _ => {
                let n = self
                    .text
                    .find(|c: char| c.is_whitespace() || ",])".contains(c))
                    .unwrap_or(self.text.len());
                let (value, rest) = self.text.split_at(n);
                self.text = rest;
                match value {
                    "True" => Ok(Value::Bool(true)),
                    "False" => Ok(Value::Bool(false)),
                    "None" => Ok(Value::Null),
                    _ => {
                        let n = crate::integer::literal(value)
                            .ok_or_else(|| format!("invalid predicate literal {value:?}"))?;
                        Ok(Value::Number(
                            n.to_string().parse::<Number>().map_err(|e| e.to_string())?,
                        ))
                    }
                }
            }
        }
    }
}
pub(crate) fn read(text: &str) -> Result<Value> {
    let mut reader = Reader {
        text,
        controls: false,
    };
    let v = reader.value()?;
    if reader.peek().is_some() {
        return Err("unexpected suffix in predicate literal".into());
    }
    Ok(v)
}
pub(crate) fn control(text: &str) -> Result<Value> {
    let mut reader = Reader {
        text,
        controls: true,
    };
    let value = reader.value()?;
    if !value.is_object() || reader.peek().is_some() {
        return Err("invalid ControlExpr report".into());
    }
    Ok(value)
}
pub(crate) fn tuple(items: Vec<String>) -> String {
    let comma = if items.len() == 1 { "," } else { "" };
    format!("({}{comma})", items.join(", "))
}
pub(crate) fn tuple_repr(v: &Value) -> String {
    match v.as_array() {
        Some(seq) => tuple(seq.iter().map(tuple_repr).collect()),
        None => repr(v),
    }
}
pub(crate) fn repr(v: &Value) -> String {
    match v {
        Value::String(s) => quoted_name(s),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Null => "None".into(),
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", quoted_name(k), repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        v => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_nested_named_control_expressions_without_interpreting_calls() {
        let raw = "ControlExpr(kind='OP', operation='ADD', args=(ControlExpr(kind='CONST',value=1),ControlExpr(kind='CONST',value=-2)))";
        let v = control(raw).unwrap();
        assert_eq!(v["args"][1]["value"], -2);
        assert!(read(raw).is_err());
        assert!(control("ControlExpr(kind='CONST', value=other())").is_err());
        assert!(control("ControlExpr('CONST')").is_err());
        assert!(control("ControlExpr(kind='CONST',kind='OP')").is_err());
    }
    #[test]
    fn reads_only_literals_and_preserves_escaped_source_names() {
        assert_eq!(
            read("('OP', 'AND', (('STATE', 'r\\x27s'), ['CONST', -0x10]))").unwrap(),
            serde_json::json!(["OP", "AND", [["STATE", "r's"], ["CONST", -16]]])
        );
        assert!(read("('STATE', name())").is_err());
        assert!(read("('CONST', 1) trailing").is_err());
    }
}
