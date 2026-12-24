//! Translating the words that are selected, with DeepL and the user's own key.
use std::{io::Write, os::windows::process::CommandExt, process::{Command, Stdio}};

pub fn good_key(key: &str) -> bool {
    (20..100).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
}

/// What DeepL calls the language of this Windows.
pub fn language(locale: &str) -> String {
    let l = locale.to_uppercase();
    match l.split('-').next().unwrap_or("") {
        "" => "EN-US".into(),
        "EN" => if matches!(l.as_str(), "EN-GB" | "EN-AU" | "EN-NZ" | "EN-IE") { "EN-GB" } else { "EN-US" }.into(),
        "PT" => if l == "PT-BR" { "PT-BR" } else { "PT-PT" }.into(),
        "NO" | "NN" => "NB".into(),
        other => other.into(),
    }
}

/// What curl reads from its input, so that no other program sees the key or the words.
fn order(at: &str, key: &str, words: &str, to: &str) -> String {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let body = serde_json::json!({ "text": [words], "target_lang": to }).to_string();
    format!("url = \"{at}\"\nheader = \"Authorization: DeepL-Auth-Key {}\"\nheader = \"Content-Type: application/json\"\ndata-raw = \"{}\"\n", quote(key), quote(&body))
}

fn answer(out: &str) -> Result<String, &'static str> {
    let (body, code) = out.rsplit_once('\n').unwrap_or(("", out));
    match code.trim() {
        "200" => serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v["translations"][0]["text"].as_str().map(str::to_string)).ok_or("DeepL gave no answer. Try again."),
        "403" => Err("DeepL does not know this key. Change it in Settings."),
        "456" => Err("Your DeepL key has used up its words for this month."),
        "429" => Err("DeepL is busy. Try again in a moment."),
        "400" => Err("DeepL can't translate into the language of your Windows."),
        _ => Err("DeepL could not be reached."),
    }
}

/// Slow.
pub fn translate(key: &str, words: &str, to: &str) -> Result<String, &'static str> {
    let own = std::env::var("AQUALITE_DEEPL").ok().filter(|_| cfg!(debug_assertions)); // only for testing
    let at = own.unwrap_or_else(|| format!("https://api{}.deepl.com/v2/translate", if key.ends_with(":fx") { "-free" } else { "" }));
    let words: String = words.chars().take(5000).collect();
    let run = || -> std::io::Result<String> {
        let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe");
        let mut c = Command::new(curl).args(["-qsg", "-m", "15", "-w", "\\n%{http_code}", "-K", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(0x0800_0000).spawn()?;
        c.stdin.take().map(|mut i| i.write_all(order(&at, key, &words, to).as_bytes())).transpose()?;
        Ok(String::from_utf8_lossy(&c.wait_with_output()?.stdout).into_owned())
    };
    answer(&run().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talking_to_deepl() {
        assert!(good_key("12345678-abcd-1234-abcd-1234567890ab:fx") && !good_key("short") && !good_key("12345678 abcd\n1234567890"));
        assert_eq!(["en-US", "en-GB", "he-IL", "pt-BR", "nn-NO", ""].map(language), ["EN-US", "EN-GB", "HE", "PT-BR", "NB", "EN-US"]);
        // JSON and curl each have quotes of their own
        assert!(order("https://x/", "k", "a \"b\" \\ c", "DE").contains(r#"\"text\":[\"a \\\"b\\\" \\\\ c\"]"#));
        assert_eq!(answer("{\"translations\":[{\"text\":\"Guten\\nTag\"}]}\n200"), Ok("Guten\nTag".into()));
        assert!(answer("{}\n403").is_err() && answer("").is_err() && answer("x\n200").is_err());
    }
}
