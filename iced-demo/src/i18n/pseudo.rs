pub fn pseudo(s: &str) -> String {
    let mut inside = false;
    let mut letters = String::new();
    for c in s.chars() {
        match c {
            '\u{2068}' => inside = true,
            '\u{2069}' => inside = false,
            _ if !inside && c.is_alphabetic() => letters.push(c),
            _ => {}
        }
    }
    let extra = letters
        .chars()
        .take((letters.chars().count() * 2).div_ceil(5))
        .collect::<String>();
    // i18n-ignore: Pseudo-locale markers for layout tests.
    format!("[!!{s}{extra}!!]")
}
