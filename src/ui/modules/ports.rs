//! Listening ports module — local TCP listeners spawned inside this session
//! or working inside this repository, with clickable `http://localhost:PORT`
//! hyperlinks.

use crate::ports::ListeningPort;
use crate::terminal::escape::{color, fg, hyperlink, RESET, RESET_UNDERLINE, UNDERLINE};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

pub(crate) fn ports_natural_rows(ports: &[ListeningPort]) -> u16 {
    if ports.is_empty() {
        2
    } else {
        1 + (ports.len() as u16).min(8)
    }
}

pub(crate) fn render_ports_rows(
    width: u16,
    data_rows: u16,
    ports: &[ListeningPort],
    loading: bool,
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let left_hdr = format!("{}Ports{}", fg(color::CYAN), RESET);
    let right_hdr = if loading {
        format!("{}scanning…{}", fg(color::GRAY), RESET)
    } else if ports.is_empty() {
        format!("{}none{}", fg(color::DARK_GRAY), RESET)
    } else {
        format!("{}{} listening{}", fg(color::GREEN), ports.len(), RESET)
    };
    let gap = inner.saturating_sub(strip_ansi_len(&left_hdr) + strip_ansi_len(&right_hdr));
    out.push(pad_module_row(
        &format!("{left_hdr}{:gap$}{right_hdr}", ""),
        inner,
    ));

    let available = data_rows.saturating_sub(1);
    if available == 0 {
        return out;
    }

    if ports.is_empty() {
        let msg = if loading {
            "Checking session & repo listeners…"
        } else {
            "No local ports in this session or repo"
        };
        out.push(pad_module_row(
            &format!(
                "{}{}{}",
                fg(color::DARK_GRAY),
                truncate_to_width(msg, inner),
                RESET
            ),
            inner,
        ));
        while out.len() < data_rows {
            out.push(format!(" {:inner$} ", ""));
        }
        return out;
    }

    for idx in 0..available {
        let Some(entry) = ports.get(idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };

        let dot_color = if entry.from_session {
            color::GREEN
        } else {
            color::CYAN
        };
        let port_text = format!(":{}", entry.port);
        let linked_port = hyperlink(
            &entry.url,
            &format!("{UNDERLINE}{port_text}{RESET_UNDERLINE}"),
        );
        let prefix = format!(
            "{}●{} {}{linked_port}{} ",
            fg(dot_color),
            RESET,
            fg(color::CYAN),
            RESET
        );
        let prefix_w = strip_ansi_len(&prefix);

        let tag = if entry.from_session {
            format!("{}session · {}{}", fg(color::DARK_GRAY), entry.pid, RESET)
        } else {
            format!("{}repo · {}{}", fg(color::DARK_GRAY), entry.pid, RESET)
        };
        let tag_w = strip_ansi_len(&tag);
        let show_tag = inner >= prefix_w + tag_w + 8;
        let right = if show_tag { tag } else { String::new() };
        let right_w = strip_ansi_len(&right);
        let cmd_budget = inner.saturating_sub(prefix_w + right_w + usize::from(right_w > 0));
        let cmd = truncate_to_width(&entry.command, cmd_budget);
        let left = format!("{prefix}{cmd}");
        let left_w = strip_ansi_len(&left);
        let pad = inner.saturating_sub(left_w + right_w);
        let content = if right.is_empty() {
            left
        } else {
            format!("{left}{:pad$}{right}", "")
        };
        out.push(pad_module_row(&content, inner));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_ports_with_clickable_localhost_links() {
        let ports = vec![ListeningPort {
            port: 3000,
            pid: 4242,
            command: "next-server".into(),
            address: "127.0.0.1".into(),
            url: "http://localhost:3000".into(),
            from_session: true,
        }];
        let rows = render_ports_rows(44, 3, &ports, false);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].contains("1 listening"));
        assert!(rows[1].contains("http://localhost:3000"));
        assert!(rows[1].contains(":3000"));
        assert!(rows[1].contains("next-server"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 44);
        }
    }
}
