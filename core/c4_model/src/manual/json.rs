//! LikeC4 writes JSON5.stringify output. Translate the writer's string
//! escapes, bare keys and trailing commas without evaluating any source.
//! serde_json still validates nesting, numbers and the resulting document.
use std::iter::Peekable;
use std::str::Chars;

pub(super) fn read(text: &str) -> Result<serde_json::Value, String> {
    let mut input = text.chars().peekable();
    let mut json = String::with_capacity(text.len());
    let mut comma = false;
    while let Some(c) = input.next() {
        match c {
            '/' if input.next_if_eq(&'/').is_some() => {
                input.by_ref().take_while(|&c| c != '\n').for_each(drop);
                json.push('\n');
                continue;
            }
            '/' if input.next_if_eq(&'*').is_some() => {
                loop {
                    match input.next().ok_or("unfinished block comment")? {
                        '*' if input.next_if_eq(&'/').is_some() => break,
                        '\n' => json.push('\n'),
                        _ => {}
                    }
                }
                json.push(' ');
                continue;
            }
            c if c.is_whitespace() || c == '\u{feff}' => {
                json.push(if c == '\n' { '\n' } else { ' ' });
                continue;
            }
            _ => {}
        }
        if comma && !matches!(c, '}' | ']') {
            json.push(',');
        }
        comma = c == ',';
        match c {
            ',' => {}
            '\'' | '"' => string(&mut input, c, &mut json)?,
            _ if c.is_alphabetic() || matches!(c, '_' | '$') => {
                let mut word = String::from(c);
                while let Some(ch) = input.next_if(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$')) {
                    word.push(ch);
                }
                while input.next_if(|c| c.is_whitespace()).is_some() {}
                if input.peek() == Some(&':') {
                    json.push('"');
                    json.push_str(&word);
                    json.push('"');
                } else {
                    json.push_str(&word);
                }
            }
            _ => json.push(c),
        }
    }
    if comma {
        return Err("unexpected final comma".into());
    }
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

fn string(input: &mut Peekable<Chars<'_>>, quote: char, out: &mut String) -> Result<(), String> {
    out.push('"');
    while let Some(c) = input.next() {
        match c {
            c if c == quote => {
                out.push('"');
                return Ok(());
            }
            '"' => out.push_str("\\\""),
            '\\' => match input.next().ok_or("unfinished string escape")? {
                '\'' => out.push('\''),
                'x' => out.push_str("\\u00"),
                'v' => out.push_str("\\u000b"),
                '0' => out.push_str("\\u0000"),
                '\n' => {}
                c => {
                    out.push('\\');
                    out.push(c);
                }
            },
            _ => out.push(c),
        }
    }
    Err("unfinished quoted string".into())
}
