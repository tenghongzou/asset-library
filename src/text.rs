//! 搜尋切詞與排序鍵。
//!
//! SQLite 內建的 trigram 找不到兩個字的中文詞，所以中日韓文字改成「二字切分」：
//! 「海邊日落」存成 `海邊 邊日 日落 落`，查「海邊」或「日落」都能命中，
//! 查單一個字則用前綴比對。英文與數字以整個字為單位，字母與數字交界處會切開。

use unicode_normalization::UnicodeNormalization;

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x3105..=0x312F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Cjk,
    Letter,
    Digit,
    Other,
}

fn class(c: char) -> Class {
    if is_cjk(c) {
        Class::Cjk
    } else if c.is_numeric() {
        Class::Digit
    } else if c.is_alphanumeric() {
        Class::Letter
    } else {
        Class::Other
    }
}

fn normalize(s: &str) -> String {
    s.nfkc().flat_map(char::to_lowercase).collect()
}

fn runs(s: &str) -> Vec<(Class, Vec<char>)> {
    let mut out: Vec<(Class, Vec<char>)> = Vec::new();
    for c in s.chars() {
        let k = class(c);
        match out.last_mut() {
            Some((last, buf)) if *last == k => buf.push(c),
            _ => out.push((k, vec![c])),
        }
    }
    out
}

/// 寫入索引的文字。
pub fn index_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for (k, run) in runs(&normalize(s)) {
        match k {
            Class::Other => {}
            Class::Cjk => {
                for i in 0..run.len() {
                    out.extend(&run[i..run.len().min(i + 2)]);
                    out.push(' ');
                }
            }
            _ => {
                out.extend(&run);
                out.push(' ');
            }
        }
    }
    out
}

/// 把使用者輸入轉成 FTS5 查詢；空白分隔的每個詞都要符合。沒有可查的內容時回傳 None。
pub fn fts_query(input: &str) -> Option<String> {
    let input = normalize(input);
    let mut clauses: Vec<String> = Vec::new();
    for word in input.split_whitespace() {
        // 連續的英數片段要相鄰（dsc01234 → dsc 01234），最後一段允許只打一半
        let mut latin: Vec<String> = Vec::new();
        let flush = |latin: &mut Vec<String>, clauses: &mut Vec<String>| {
            if !latin.is_empty() {
                clauses.push(format!("\"{}\"*", latin.join(" ")));
                latin.clear();
            }
        };
        for (k, run) in runs(word) {
            match k {
                Class::Cjk => {
                    flush(&mut latin, &mut clauses);
                    if run.len() == 1 {
                        clauses.push(format!("\"{}\"*", run[0]));
                    } else {
                        let grams: Vec<String> =
                            run.windows(2).map(|w| w.iter().collect()).collect();
                        clauses.push(format!("\"{}\"", grams.join(" ")));
                    }
                }
                Class::Other => {}
                _ => latin.push(run.into_iter().collect()),
            }
        }
        flush(&mut latin, &mut clauses);
    }
    (!clauses.is_empty()).then(|| clauses.join(" AND "))
}

/// 自然排序鍵：數字補零，讓 img2 排在 img10 前面。
pub fn sort_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 16);
    for (k, run) in runs(&normalize(name)) {
        if k == Class::Digit {
            let digits: String = run.into_iter().collect();
            let t = digits.trim_start_matches('0');
            out.extend(std::iter::repeat_n('0', 20usize.saturating_sub(t.len())));
            out.push_str(t);
        } else {
            out.extend(run);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn hit(doc: &str, q: &str) -> bool {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(body, tokenize='unicode61 remove_diacritics 2')",
        )
        .unwrap();
        c.execute("INSERT INTO t(body) VALUES (?1)", [index_text(doc)]).unwrap();
        let Some(q) = fts_query(q) else { return false };
        c.query_row("SELECT count(*) FROM t WHERE t MATCH ?1", [q], |r| r.get::<_, i64>(0)).unwrap() > 0
    }

    #[test]
    fn chinese_words_of_any_length() {
        for q in ["海", "海邊", "邊", "日落", "落", "海邊日落", "海邊 2024", "海邊2024"] {
            assert!(hit("海邊日落_2024.jpg", q), "{q}");
        }
        assert!(!hit("海邊日落.jpg", "海日"));
        assert!(!hit("海邊日落.jpg", "邊海"));
    }

    #[test]
    fn latin_prefix_and_camera_names() {
        for q in ["dsc", "DSC012", "DSC01234", "ds", "01234", "dsc01234.arw", "ＤＳＣ"] {
            assert!(hit("DSC01234.ARW", q), "{q}");
        }
        assert!(!hit("DSC01234.ARW", "dsc99"));
    }

    #[test]
    fn hostile_input_never_breaks_query_syntax() {
        for q in ["\"", "a\" OR b", "NEAR(", "*", "a-b", "col:x", "^a", "(", "AND"] {
            hit("abc", q); // 不可 panic
        }
        assert_eq!(fts_query(" \"* "), None);
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["img10.png", "img2.png", "Img1.png"];
        v.sort_by_key(|s| sort_key(s));
        assert_eq!(v, ["Img1.png", "img2.png", "img10.png"]);
    }
}
