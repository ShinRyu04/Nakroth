use super::*;

// Split only outside parenthesized groups and quoted values. A malformed condition
// must not turn into an unconditional contribution.
fn split_top<'a>(s: &'a str, delimiter: &str) -> Option<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut depth = 0u8;
    let mut quote = None;
    let mut escape = false;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        if i < start {continue;}
        if escape {escape = false; continue;}
        if let Some(q) = quote {
            if ch == '\\' {escape=true;} else if ch == q {quote=None;}
            continue;
        }
        match ch {
            '\''|'"' => quote=Some(ch),
            '/' if s[..i].trim_end().ends_with("=~") => quote = Some('/'),
            '(' => depth=depth.checked_add(1)?,
            ')' => depth=depth.checked_sub(1)?,
            _ if depth==0 && s[i..].starts_with(delimiter) => {
                parts.push(s[start..i].trim());
                start=i+delimiter.len();
            }
            _=>{}
        }
    }
    if depth!=0 || quote.is_some() {return None;}
    parts.push(s[start..].trim());
    (!parts.iter().any(|s|s.is_empty())).then_some(parts)
}

fn regex_matches(raw: &str, text: &str) -> Option<bool> {
    thread_local! {
        static PATTERNS: std::cell::RefCell<HashMap<String, Option<regex::Regex>>> = std::cell::RefCell::new(HashMap::new());
    }
    PATTERNS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(pattern) = cache.get(raw) {
            return pattern.as_ref().map(|re| re.is_match(text));
        }
        let (source, flags) = raw.strip_prefix('/')?.rsplit_once('/')?;
        if !flags.chars().all(|flag| "imsugy".contains(flag)) { return None; }
        let pattern = regex::RegexBuilder::new(&source.replace(r"\/", "/"))
            .case_insensitive(flags.contains('i'))
            .multi_line(flags.contains('m'))
            .dot_matches_new_line(flags.contains('s'))
            .size_limit(256 * 1024)
            .dfa_size_limit(256 * 1024)
            .build().ok();
        let result = pattern.as_ref().map(|re| re.is_match(text));
        if cache.len() >= 32 { cache.clear(); }
        cache.insert(raw.to_owned(), pattern);
        result
    })
}

fn evaluate(expr:&str, keys:&HashMap<String,Value>,depth:u8)->Option<bool> {
    if depth>24 {return None;}
    let expr=expr.trim();
    for delimiter in ["||","&&"] {
        let parts=split_top(expr,delimiter)?;
        if parts.len()>1 {
            let mut ok=delimiter=="&&";
            for part in parts {
                let value=evaluate(part,keys,depth+1)?;
                if delimiter=="&&" {ok &= value;} else {ok |= value;}
            }
            return Some(ok);
        }
    }
    if let Some(body)=expr.strip_prefix('(').and_then(|s|s.strip_suffix(')')) {return evaluate(body,keys,depth+1);}
    if let Some(body)=expr.strip_prefix('!') {return Some(!evaluate(body,keys,depth+1)?);}
    for operator in ["=~"," not in "," in ","!==","===","!=","==",">=","<=",">","<"] {
        if !expr.contains(operator) { continue; }
        let parts = split_top(expr, operator)?;
        if parts.len() == 1 { continue; }
        let [name, raw] = parts.as_slice() else { return None; };
        let (name, raw) = (*name, *raw);
        if name.is_empty()||name.contains(char::is_whitespace)||raw.is_empty(){return None;}
        let actual=keys.get(name);
        if operator == "=~" {
            let text = actual.and_then(Value::as_str);
            return regex_matches(raw, text.unwrap_or_default()).map(|ok| ok && text.is_some());
        }
        if matches!(operator," in "|" not in ") {
            let found=match (actual, keys.get(raw)) {
                (Some(v),Some(Value::Array(items)))=>items.contains(v),
                (Some(Value::String(s)),Some(Value::Object(items)))=>items.contains_key(s),
                _=>false,
            };
            return Some(found != (operator==" not in "));
        }
        let expected=raw.trim_matches(['\'', '"']);
        if matches!(operator,"<"|">"|">="|"<=") {
            let Some(n)=actual.and_then(Value::as_f64) else {return Some(false)};
            let limit=expected.parse::<f64>().ok()?;
            return Some(match operator {"<"=>n<limit,">"=>n>limit,"<="=>n<=limit,_=>n>=limit});
        }
        let equal=match actual {
            Some(Value::String(text))=>text==expected,
            Some(v)=>v.to_string()==expected,
            None=>expected=="undefined",
        };
        return Some(equal!=operator.starts_with('!'));
    }
    if expr.contains(char::is_whitespace) || expr.contains(['(',')','|','&','=']) {return None;}
    Some(match expr {
        "true"=>true,"false"=>false,"isWindows"=>cfg!(windows),"isMac"=>cfg!(target_os="macos"),"isLinux"=>cfg!(target_os="linux"),
        _=>match keys.get(expr) {
            Some(Value::Bool(v))=>*v,Some(Value::String(v))=>!v.is_empty(),Some(Value::Number(n))=>n.as_f64()!=Some(0.),
            Some(Value::Array(_)|Value::Object(_))=>true,_=>false,
        }
    })
}

pub(super) fn matches_when(expr:&str,keys:&HashMap<String,Value>)->bool {
    expr.is_empty() || (expr.len()<=4096 && evaluate(expr,keys,0)==Some(true))
}

#[test]
fn nested_conditions_keep_precedence_and_quoted_operators() {
    let keys=HashMap::from([("ok".into(),Value::Bool(true)),("count".into(),Value::from(3)),("name".into(),Value::from("a || b")),("names".into(),serde_json::json!(["a || b"]))]);
    assert!(!matches_when("(ok || other) && missing",&keys));
    assert!(matches_when("!(other || missing) && count >= 3",&keys));
    assert!(matches_when("name == 'a || b' && name in names",&keys));
    assert!(matches_when(r"name =~ /^a \|\| B$/i", &keys));
    assert!(!matches_when("!(name =~ /[/)", &keys));
    assert!(matches_when("name != 'a in b'", &keys));
    assert!(!matches_when("ok || (",&keys));
    assert!(!matches_when("ok &&",&keys));
}
