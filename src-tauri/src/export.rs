use crate::es::{request_ok, EsState};
use rust_xlsxwriter::{Format, FormatAlign, Workbook};
use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::{BufWriter, Write};

pub struct ExportDoc {
    pub id: String,
    pub source: Value,
}

pub fn field_value(source: &Value, field: &str) -> Value {
    if let Some(obj) = source.as_object() {
        if let Some(v) = obj.get(field) {
            return v.clone();
        }
    }
    let mut cur = source;
    for part in field.split('.') {
        match cur.get(part) {
            Some(v) => cur = v,
            None => return Value::Null,
        }
    }
    cur.clone()
}

pub fn cell_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

/// Row as (id, Vec<values aligned with fields>)
pub fn extract_rows(docs: &[ExportDoc], fields: &[String]) -> Vec<(String, Vec<Value>)> {
    docs.iter()
        .map(|d| {
            let vals = fields
                .iter()
                .map(|f| {
                    if f == "_id" {
                        Value::String(d.id.clone())
                    } else {
                        field_value(&d.source, f)
                    }
                })
                .collect();
            (d.id.clone(), vals)
        })
        .collect()
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn write_csv(path: &str, fields: &[String], rows: &[(String, Vec<Value>)]) -> Result<(), String> {
    let f = File::create(path).map_err(|e| e.to_string())?;
    let mut w = BufWriter::new(f);
    let header: Vec<String> = fields.iter().map(|f| csv_escape(f)).collect();
    writeln!(w, "{}", header.join(",")).map_err(|e| e.to_string())?;
    for (_, vals) in rows {
        let line: Vec<String> = vals.iter().map(|v| csv_escape(&cell_text(v))).collect();
        writeln!(w, "{}", line.join(",")).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())
}

pub fn write_jsonl(path: &str, fields: &[String], rows: &[(String, Vec<Value>)]) -> Result<(), String> {
    let f = File::create(path).map_err(|e| e.to_string())?;
    let mut w = BufWriter::new(f);
    for (_, vals) in rows {
        let mut obj = Map::new();
        for (i, fld) in fields.iter().enumerate() {
            obj.insert(fld.clone(), vals[i].clone());
        }
        let line = serde_json::to_string(&Value::Object(obj)).map_err(|e| e.to_string())?;
        writeln!(w, "{line}").map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())
}

pub fn write_xlsx(path: &str, fields: &[String], rows: &[(String, Vec<Value>)]) -> Result<(), String> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let bold = Format::new().set_bold().set_align(FormatAlign::Left);
    for (c, fld) in fields.iter().enumerate() {
        sheet
            .write_string_with_format(0, c as u16, fld.as_str(), &bold)
            .map_err(|e| e.to_string())?;
    }
    for (r, (_, vals)) in rows.iter().enumerate() {
        for (c, v) in vals.iter().enumerate() {
            let row = (r + 1) as u32;
            let col = c as u16;
            match v {
                Value::Number(n) => {
                    if let Some(f) = n.as_f64() {
                        sheet.write_number(row, col, f).map_err(|e| e.to_string())?;
                    } else {
                        sheet
                            .write_string(row, col, n.to_string())
                            .map_err(|e| e.to_string())?;
                    }
                }
                other => {
                    sheet
                        .write_string(row, col, cell_text(other))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
    }
    sheet.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;
    workbook.save(path).map_err(|e| e.to_string())
}

fn doc_from_hit(h: &Value) -> ExportDoc {
    ExportDoc {
        id: h.get("_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        source: h.get("_source").cloned().unwrap_or(Value::Null),
    }
}

const SCROLL_BATCH: usize = 1000;
const MAX_ROWS: usize = 200_000;

/// Fetch documents for export. `scope`: "all" (scroll) or "page" (single from/size query).
pub fn fetch_docs(
    state: &EsState,
    cluster_id: &str,
    index: &str,
    query_body: &Value,
    scope: &str,
    from: usize,
    size: usize,
) -> Result<Vec<ExportDoc>, String> {
    let mut docs = Vec::new();
    let search_path = format!("{index}/_search");
    if scope == "page" {
        let mut body = query_body.clone();
        if let Some(o) = body.as_object_mut() {
            o.insert("from".into(), json!(from));
            o.insert("size".into(), json!(size));
        }
        let resp = request_ok(state, cluster_id, "POST", &search_path, Some(&body))?;
        if let Some(hits) = resp.body.pointer("/hits/hits").and_then(|x| x.as_array()) {
            docs = hits.iter().map(doc_from_hit).collect();
        }
        return Ok(docs);
    }
    // scroll for the full result set
    let mut body = query_body.clone();
    if let Some(o) = body.as_object_mut() {
        o.remove("from");
        o.insert("size".into(), json!(SCROLL_BATCH));
    }
    let resp = request_ok(
        state,
        cluster_id,
        "POST",
        &format!("{index}/_search?scroll=1m"),
        Some(&body),
    )?;
    let mut scroll_id = resp
        .body
        .get("_scroll_id")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(hits) = resp.body.pointer("/hits/hits").and_then(|x| x.as_array()) {
        docs.extend(hits.iter().map(doc_from_hit));
    }
    while !scroll_id.is_empty() && docs.len() < MAX_ROWS {
        let resp = request_ok(
            state,
            cluster_id,
            "POST",
            "_search/scroll",
            Some(&json!({"scroll": "1m", "scroll_id": scroll_id})),
        )?;
        let hits = resp
            .body
            .pointer("/hits/hits")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        if hits.is_empty() {
            break;
        }
        docs.extend(hits.iter().map(doc_from_hit));
        scroll_id = resp
            .body
            .get("_scroll_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
    }
    if !scroll_id.is_empty() {
        let _ = crate::es::request(
            state,
            cluster_id,
            "DELETE",
            "_search/scroll",
            Some(&json!({"scroll_id": [scroll_id]})),
        );
    }
    Ok(docs)
}

pub fn write_file(path: &str, format: &str, fields: &[String], rows: &[(String, Vec<Value>)]) -> Result<(), String> {
    match format {
        "csv" => write_csv(path, fields, rows),
        "jsonl" => write_jsonl(path, fields, rows),
        _ => write_xlsx(path, fields, rows),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_docs() -> Vec<ExportDoc> {
        vec![
            ExportDoc {
                id: "1".into(),
                source: json!({"order_no":"A-1","amount":12.5,"user":{"name":"张三","id":7},"tags":["x","y"]}),
            },
            ExportDoc {
                id: "2".into(),
                source: json!({"order_no":"A,2","amount":3,"note":"he said \"hi\"","user":{"name":"李四"}}),
            },
        ]
    }

    #[test]
    fn field_value_supports_nested_and_direct_dotted_keys() {
        let v = json!({"user": {"name": "n"}, "a.b": 5});
        assert_eq!(field_value(&v, "user.name"), json!("n"));
        assert_eq!(field_value(&v, "a.b"), json!(5));
        assert_eq!(field_value(&v, "missing.deep"), Value::Null);
    }

    #[test]
    fn extract_and_write_csv() {
        let fields: Vec<String> = ["_id", "order_no", "amount", "user.name", "tags"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = extract_rows(&sample_docs(), &fields);
        assert_eq!(rows.len(), 2);
        assert_eq!(cell_text(&rows[0].1[3]), "张三");
        assert_eq!(cell_text(&rows[0].1[4]), "[\"x\",\"y\"]");
        let dir = std::env::temp_dir().join("esh_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("out.csv");
        write_csv(p.to_str().unwrap(), &fields, &rows).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("_id,order_no,amount,user.name,tags"));
        assert!(text.contains("\"A,2\""));
    }

    #[test]
    fn write_xlsx_and_jsonl() {
        let fields: Vec<String> = ["_id", "order_no", "amount", "user.name"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = extract_rows(&sample_docs(), &fields);
        let dir = std::env::temp_dir().join("esh_test");
        std::fs::create_dir_all(&dir).unwrap();
        let xp = dir.join("out.xlsx");
        write_xlsx(xp.to_str().unwrap(), &fields, &rows).unwrap();
        let meta = std::fs::metadata(&xp).unwrap();
        assert!(meta.len() > 2000, "xlsx should be a valid zip archive");
        // zip magic PK
        let bytes = std::fs::read(&xp).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        let jp = dir.join("out.jsonl");
        write_jsonl(jp.to_str().unwrap(), &fields, &rows).unwrap();
        let text = std::fs::read_to_string(&jp).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let v: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v["amount"], json!(12.5));
    }
}
