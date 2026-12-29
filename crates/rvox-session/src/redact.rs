//! Folder names and the user name in the copies of a report are replaced by placeholders. The log
//! on the computer itself keeps them.

use std::collections::HashMap;

/// Replaces folders by `<folder N>` (the same folder always by the same number) and the user
/// name by `<user>`. The last part of a path (the file name) stays.
pub struct Redactor {
    user: String,
    folders: HashMap<String, usize>,
}

/// Where a path ends at the latest: these cannot be in a file name, or separate it from words.
fn path_end(s: &str) -> usize {
    let stops = ['"', '<', '>', '|', '*', '?', '\t', '\n', '\r'];
    let mut end = s.find(stops).unwrap_or(s.len());
    for word in [": ", "; ", " -> ", "' "] {
        if let Some(i) = s[..end].find(word) {
            end = i;
        }
    }
    end
}

/// The length of the start of an absolute path at the start of `s`: `C:\`, `\\server`, or a
/// home folder of Linux or macOS. `before`: the character in front of it.
fn path_start(s: &str, before: Option<char>) -> bool {
    let b = s.as_bytes();
    let free = !before.is_some_and(|c| c.is_ascii_alphanumeric());
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') && free;
    // "https://..." has a letter in front of its "s:".
    let unc = b.len() >= 3 && b[0] == b'\\' && b[1] == b'\\' && before != Some('\\');
    let unix = free && before != Some(':') && before != Some('/') && ["/home/", "/Users/", "/mnt/", "/media/", "/data/", "/tmp/"].iter().any(|p| s.starts_with(p));
    let relative = free && before != Some('\\') && before != Some('.') && (s.starts_with(".\\") || s.starts_with("..\\"));
    drive || unc || unix || relative
}

impl Redactor {
    /// `user`: the name of the Windows user (empty: none).
    pub fn new(user: &str) -> Self {
        Self { user: user.to_string(), folders: HashMap::new() }
    }

    fn folder(&mut self, prefix: &str) -> usize {
        // The same folder written with other separators or capitals is the same folder.
        let mut key = prefix.to_lowercase().replace('/', "\\");
        while key.contains("\\\\") {
            key = key.replace("\\\\", "\\");
        }
        let n = self.folders.len() + 1;
        *self.folders.entry(key).or_insert(n)
    }

    fn one_path(&mut self, path: &str) -> String {
        let cut = path.trim_end_matches(['\\', '/']);
        match cut.rfind(['\\', '/']) {
            Some(i) => {
                let folder = cut[..i].trim_end_matches(['\\', '/']);
                let sep = if cut.as_bytes()[i] == b'/' { '/' } else { '\\' };
                let n = self.folder(folder);
                format!("<folder {n}>{sep}{}", &path[i + 1..])
            }
            // A drive alone.
            None => path.to_string(),
        }
    }

    pub fn text(&mut self, input: &str) -> String {
        // The header of a run log: a relative path on the command line names folders too.
        if let Some(at) = input.find("command line: ") {
            let end = input[at..].find('\n').map_or(input.len(), |n| at + n);
            let line = self.command_line(&input[at..end]);
            let head = self.paths(&input[..at]);
            let tail = self.text(&input[end..]);
            return head + &line + &tail;
        }
        self.paths(input)
    }

    /// Each part in quotes that holds a separator is one path, relative or not.
    fn command_line(&mut self, line: &str) -> String {
        let mut out = Vec::new();
        for (i, part) in line.split('"').enumerate() {
            let is_path = i % 2 == 1 && part.contains(['\\', '/']) && !part.contains("://");
            out.push(if is_path { self.one_path(part) } else { part.to_string() });
        }
        self.hide_user(&out.join("\""))
    }

    fn paths(&mut self, input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        let mut before = None;
        while let Some(c) = rest.chars().next() {
            if path_start(rest, before) {
                let mut end = path_end(rest);
                // A second path on the same line starts a new one.
                let mut last = before;
                for (i, ch) in rest[..end].char_indices() {
                    if i > 2 && last == Some(' ') && path_start(&rest[i..], last) {
                        end = i;
                        break;
                    }
                    last = Some(ch);
                }
                let path = &rest[..end];
                out.push_str(&self.one_path(path));
                before = path.chars().next_back();
                rest = &rest[end..];
            } else {
                out.push(c);
                before = Some(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        self.hide_user(&out)
    }

    fn hide_user(&self, text: &str) -> String {
        if self.user.len() < 2 {
            return text.to_string();
        }
        let (low, user) = (text.to_ascii_lowercase(), self.user.to_ascii_lowercase());
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for (i, _) in low.match_indices(&user) {
            out.push_str(&text[done..i]);
            out.push_str("<user>");
            done = i + user.len();
        }
        out.push_str(&text[done..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(text: &str) -> String {
        Redactor::new("jdoe").text(text)
    }

    #[test]
    fn folders_and_the_user_go_and_file_names_stay() {
        let mut red = Redactor::new("JDoe");
        assert_eq!(red.text(r"opened D:\Work Data\set one\slice_0001.bmp"), r"opened <folder 1>\slice_0001.bmp");
        assert_eq!(red.text(r#"click "d:/work data/SET ONE/other.tif" now"#), r#"click "<folder 1>/other.tif" now"#);
        assert_eq!(red.text(r"saved to E:\x\y.csv: 3 rows"), r"saved to <folder 2>\y.csv: 3 rows");
        assert_eq!(red.text(r"log of jdoe in C:\Users\jdoe\AppData\a.log"), r"log of <user> in <folder 3>\a.log");
    }

    #[test]
    fn other_forms_of_paths() {
        assert_eq!(r(r"\\server\share\lab\scan"), r"<folder 1>\scan");
        assert_eq!(r(r#"path "D:\\lab\\person\\s.log""#), r#"path "<folder 1>\s.log""#);
        assert_eq!(r("/home/abc/lab/s.log"), "<folder 1>/s.log");
        assert_eq!(r(r"rvox.exe ..\lab\scan --backend dx12"), r"rvox.exe <folder 1>\scan --backend dx12");
        assert_eq!(r(r"moved D:\a\b.txt D:\c\d.txt"), r"moved <folder 1>\b.txt <folder 2>\d.txt");
        assert_eq!(r(r"C:\Program Files (x86)\RVox\rvox.exe"), r"<folder 1>\rvox.exe");
    }

    #[test]
    fn the_command_line_of_the_header() {
        let text = "a\nx run: command line: \"C:\\tools\\rvox.exe\" --tour \"lab/person/a.tour\" --backend dx12\nb D:\\q\\r.txt";
        assert_eq!(r(text), "a\nx run: command line: \"<folder 1>\\rvox.exe\" --tour \"<folder 2>/a.tour\" --backend dx12\nb <folder 3>\\r.txt");
    }

    #[test]
    fn text_without_paths_is_not_changed() {
        for t in ["see https://github.com/x/y/releases", "step 2/3 done at 10:15:00.000", "ratio a/b", "value 1 -> 2"] {
            assert_eq!(r(t), t);
        }
    }
}
