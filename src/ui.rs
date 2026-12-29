use anstyle::{AnsiColor, Color, Style};

#[allow(dead_code)]
pub struct UI;

#[allow(dead_code)]
impl UI {
    pub fn bold() -> Style {
        Style::new().bold()
    }

    pub fn cyan() -> Style {
        Style::new().fg_color(Some(Color::Ansi(AnsiColor::Cyan)))
    }

    pub fn green() -> Style {
        Style::new().fg_color(Some(Color::Ansi(AnsiColor::Green)))
    }

    pub fn yellow() -> Style {
        Style::new().fg_color(Some(Color::Ansi(AnsiColor::Yellow)))
    }

    pub fn red() -> Style {
        Style::new().fg_color(Some(Color::Ansi(AnsiColor::Red)))
    }

    pub fn magenta() -> Style {
        Style::new().fg_color(Some(Color::Ansi(AnsiColor::Magenta)))
    }

    pub fn print_banner(offline: bool) {
        let title_style = Style::new()
            .bold()
            .fg_color(Some(Color::Ansi(AnsiColor::Cyan)));
        let subtitle_style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::BrightBlack)));
        let offline_style = Style::new()
            .bold()
            .fg_color(Some(Color::Ansi(AnsiColor::Green)));

        println!(
            "{title_style}╔══════════════════════════════════════════════════════════════════╗{title_style:#}"
        );
        println!(
            "{title_style}║                    OPEN AGENT HARNESS v0.2.0                     ║{title_style:#}"
        );
        println!(
            "{title_style}║   Amy • Edith • Jessica • Nora • Sofia • Tess                    ║{title_style:#}"
        );
        println!(
            "{title_style}╚══════════════════════════════════════════════════════════════════╝{title_style:#}"
        );
        if offline {
            println!(
                "{offline_style}⚡ OFFLINE MODE ACTIVE{offline_style:#} {subtitle_style}• Zero external network dependencies • Local policy enforced{subtitle_style:#}\n"
            );
        } else {
            println!(
                "{subtitle_style}Protocol & Invariant Enforcement • Handoff Tracking • Independent Verification{subtitle_style:#}\n"
            );
        }
    }

    pub fn badge(text: &str, color: AnsiColor) -> String {
        let style = Style::new().bold().fg_color(Some(Color::Ansi(color)));
        format!("{style}[{text}]{style:#}")
    }
}
