//! Help: the guide, split into its sections so each one can be read on its own.

use super::theme;
use crate::guide;
use eframe::egui::{Label, RichText, ScrollArea, TextWrapMode, Ui};

pub fn show(ui: &mut Ui, sections: &[guide::Section]) {
    ui.label(theme::heading("Help"));
    ui.add_space(6.0);
    if sections.is_empty() {
        ui.label("Loading...");
        return;
    }
    let colours = theme::of(ui);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (index, section) in sections.iter().enumerate() {
            if !section.title.is_empty() {
                if index > 0 {
                    ui.add_space(16.0);
                }
                ui.label(theme::section(&section.title));
                ui.add_space(4.0);
            }
            for line in &section.lines {
                if line.is_empty() {
                    ui.add_space(5.0);
                } else {
                    ui.add(
                        Label::new(RichText::new(line).color(colours.text))
                            .selectable(true)
                            .wrap_mode(TextWrapMode::Wrap),
                    );
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_has_a_title_or_is_the_introduction() {
        let sections = guide::sections();
        assert!(sections[0].title.is_empty());
        for section in &sections[1..] {
            assert!(!section.title.is_empty());
            assert!(!section.lines.is_empty());
        }
    }
}
