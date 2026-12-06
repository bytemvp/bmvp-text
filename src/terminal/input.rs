/// 将 GPUI 按键事件编码为标准 VT100 / xterm 控制序列
pub fn encode_key_event(
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    // Ctrl + 字母或特殊字符
    if ctrl && !alt {
        if key.len() == 1 {
            let ch = key.chars().next()?;
            let lower = ch.to_ascii_lowercase();
            if lower.is_ascii_lowercase() {
                let code = (lower as u8) - b'a' + 1;
                return Some(vec![code]);
            }
            match ch {
                '@' | ' ' => return Some(vec![0x00]),
                '[' => return Some(vec![0x1b]),
                '\\' => return Some(vec![0x1c]),
                ']' => return Some(vec![0x1d]),
                '^' => return Some(vec![0x1e]),
                '_' => return Some(vec![0x1f]),
                _ => {}
            }
        } else if key == "space" {
            return Some(vec![0x00]);
        } else if key == "backspace" {
            return Some(vec![0x08]);
        }
    }

    let modifier_code = modifier_param(shift, alt, ctrl);

    match key {
        "enter" => {
            if alt {
                Some(vec![0x1b, b'\r'])
            } else {
                Some(vec![b'\r'])
            }
        }
        "backspace" => {
            if alt {
                Some(vec![0x1b, 0x7f])
            } else {
                Some(vec![0x7f])
            }
        }
        "tab" => {
            if shift {
                Some(b"\x1b[Z".to_vec())
            } else if alt {
                Some(vec![0x1b, b'\t'])
            } else {
                Some(vec![b'\t'])
            }
        }
        "escape" => Some(vec![0x1b]),
        "up" | "down" | "right" | "left" => {
            let suffix = match key {
                "up" => b'A',
                "down" => b'B',
                "right" => b'C',
                "left" => b'D',
                _ => unreachable!(),
            };
            if let Some(m) = modifier_code {
                Some(format!("\x1b[1;{}{}", m, suffix as char).into_bytes())
            } else if app_cursor {
                Some(vec![0x1b, b'O', suffix])
            } else {
                Some(vec![0x1b, b'[', suffix])
            }
        }
        "home" => Some(encode_csi_final(b'H', modifier_code, app_cursor)),
        "end" => Some(encode_csi_final(b'F', modifier_code, app_cursor)),
        "insert" => Some(encode_tilde(2, modifier_code)),
        "delete" => Some(encode_tilde(3, modifier_code)),
        "pageup" => Some(encode_tilde(5, modifier_code)),
        "pagedown" => Some(encode_tilde(6, modifier_code)),
        "f1" => Some(encode_f1_to_f4(b'P', modifier_code)),
        "f2" => Some(encode_f1_to_f4(b'Q', modifier_code)),
        "f3" => Some(encode_f1_to_f4(b'R', modifier_code)),
        "f4" => Some(encode_f1_to_f4(b'S', modifier_code)),
        "f5" => Some(encode_tilde(15, modifier_code)),
        "f6" => Some(encode_tilde(17, modifier_code)),
        "f7" => Some(encode_tilde(18, modifier_code)),
        "f8" => Some(encode_tilde(19, modifier_code)),
        "f9" => Some(encode_tilde(20, modifier_code)),
        "f10" => Some(encode_tilde(21, modifier_code)),
        "f11" => Some(encode_tilde(23, modifier_code)),
        "f12" => Some(encode_tilde(24, modifier_code)),
        _ if alt && !ctrl && key.len() == 1 => {
            let byte = key.as_bytes()[0];
            if byte.is_ascii() {
                Some(vec![0x1b, byte])
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 编码粘贴文本（支持 Bracketed Paste Mode 与换行归一化）
pub fn encode_paste(text: &str, bracketed_paste: bool) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed_paste {
        let mut out = Vec::with_capacity(normalized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

fn modifier_param(shift: bool, alt: bool, ctrl: bool) -> Option<u8> {
    let mut code = 1u8;
    if shift {
        code += 1;
    }
    if alt {
        code += 2;
    }
    if ctrl {
        code += 4;
    }
    (code > 1).then_some(code)
}

fn encode_csi_final(final_byte: u8, modifier: Option<u8>, app_cursor: bool) -> Vec<u8> {
    if let Some(m) = modifier {
        format!("\x1b[1;{}{}", m, final_byte as char).into_bytes()
    } else if app_cursor {
        vec![0x1b, b'O', final_byte]
    } else {
        vec![0x1b, b'[', final_byte]
    }
}

fn encode_tilde(code: u8, modifier: Option<u8>) -> Vec<u8> {
    if let Some(m) = modifier {
        format!("\x1b[{};{}~", code, m).into_bytes()
    } else {
        format!("\x1b[{}~", code).into_bytes()
    }
}

fn encode_f1_to_f4(final_byte: u8, modifier: Option<u8>) -> Vec<u8> {
    if let Some(m) = modifier {
        format!("\x1b[1;{}{}", m, final_byte as char).into_bytes()
    } else {
        vec![0x1b, b'O', final_byte]
    }
}

#[cfg(test)]
mod tests {
    use super::{encode_key_event, encode_paste};

    #[test]
    fn test_encode_basic_and_ctrl_keys() {
        assert_eq!(
            encode_key_event("enter", false, false, false, false),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key_event("backspace", false, false, false, false),
            Some(vec![0x7f])
        );
        assert_eq!(
            encode_key_event("tab", false, false, false, false),
            Some(b"\t".to_vec())
        );
        assert_eq!(
            encode_key_event("tab", false, false, true, false),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            encode_key_event("escape", false, false, false, false),
            Some(vec![0x1b])
        );
        assert_eq!(
            encode_key_event("c", true, false, false, false),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_key_event("D", true, false, false, false),
            Some(vec![0x04])
        );
        assert_eq!(
            encode_key_event("l", true, false, false, false),
            Some(vec![0x0c])
        );
    }

    #[test]
    fn test_encode_cursor_fkeys_and_alt() {
        assert_eq!(
            encode_key_event("up", false, false, false, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key_event("up", false, false, false, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key_event("right", true, false, false, false),
            Some(b"\x1b[1;5C".to_vec())
        );
        assert_eq!(
            encode_key_event("delete", false, false, false, false),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode_key_event("f1", false, false, false, false),
            Some(b"\x1bOP".to_vec())
        );
        assert_eq!(
            encode_key_event("f5", false, false, true, false),
            Some(b"\x1b[15;2~".to_vec())
        );
        assert_eq!(
            encode_key_event("b", false, true, false, false),
            Some(vec![0x1b, b'b'])
        );
    }

    #[test]
    fn test_encode_paste_modes() {
        assert_eq!(encode_paste("echo 1\r\necho 2", false), b"echo 1\recho 2");
        assert_eq!(
            encode_paste("ls\n", true),
            b"\x1b[200~ls\r\x1b[201~".to_vec()
        );
    }
}
