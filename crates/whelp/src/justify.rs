pub fn justify_text(bytes: Vec<u8>, width: usize) -> Result<Vec<u8>, std::string::FromUtf8Error> {
    let text = String::from_utf8(bytes)?;
    let words: Vec<&str> = text.split_whitespace().collect();

    if words.is_empty() {
        return Ok(Vec::new());
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current_line: Vec<&str> = Vec::new();
    let mut current_len = 0;

    for &word in &words {
        let word_len = word.len();
        if current_line.is_empty() {
            current_line.push(word);
            current_len = word_len;
        } else if current_len + 1 + word_len <= width {
            current_line.push(word);
            current_len += 1 + word_len;
        } else {
            lines.push(justify_line(&current_line, width, false));
            current_line = vec![word];
            current_len = word_len;
        }
    }

    if !current_line.is_empty() {
        lines.push(justify_line(&current_line, width, true));
    }

    let output = lines.join("\n");
    Ok(output.into_bytes())
}

pub fn justify_line(words: &[&str], width: usize, is_last: bool) -> String {
    if words.is_empty() {
        return " ".repeat(width);
    }

    if words.len() == 1 || is_last {
        let mut line = words.join(" ");
        line.push_str(&" ".repeat(width.saturating_sub(line.len())));
        return line;
    }

    let total_chars: usize = words.iter().map(|w| w.len()).sum();
    let total_spaces = width - total_chars;
    let gaps = words.len() - 1;
    let base_spaces = total_spaces / gaps;
    let extra_spaces = total_spaces % gaps;

    let mut line = String::with_capacity(width);
    for (i, &word) in words.iter().enumerate() {
        line.push_str(word);
        if i < gaps {
            let spaces = base_spaces + if i < extra_spaces { 1 } else { 0 };
            line.push_str(&" ".repeat(spaces));
        }
    }

    if line.len() < width {
        line.push_str(&" ".repeat(width - line.len()));
    }

    line
}
