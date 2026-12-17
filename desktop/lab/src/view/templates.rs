//! « Modèles de projet » (lot L-14): the project made, the form of a project when open, then
//! the catalog, one row per template with « Nom et dossier… » and « Créer ».

use iced::widget::{Column, column, row};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, Opener};
use crate::templates::{self, Failure, Git, TEMPLATES, Template};

impl App {
    /// The project made, the form, then the catalog, scrolled together: a small window keeps
    /// the catalog within reach.
    pub(super) fn templates_section(&self) -> Element<'_, Message> {
        iced::widget::responsive(move |size| {
            let narrow = size.width < look::NARROW_TEMPLATES;
            let mut content = Column::new().spacing(look::PAGE_GAP);
            if let Some(made) = self.made_view() {
                content = content.push(made);
            }
            if let Some(form) = self.project_form_view() {
                content = content.push(form);
            }
            let mut rows = Column::new().spacing(look::ROW_GAP);
            for (n, template) in TEMPLATES.iter().enumerate() {
                if n > 0 {
                    rows = rows.push(ui::divider());
                }
                rows = rows.push(self.template_row(template, narrow));
            }
            let content = content.push(ui::card(rows).width(Length::Fill));
            sherlock_ui::scroll::scroll(content)
                .height(Length::Fill)
                .into()
        })
        .into()
    }

    /// A template: its icon, name, line and dev container; « Nom et dossier… » and « Créer »,
    /// « Création… » while its project is written; why it was not, under it.
    fn template_row(&self, template: &'static Template, narrow: bool) -> Element<'_, Message> {
        let p = color::palette();
        let projects = &self.projects;
        let free = projects.making.is_none();
        let mut texts = column![
            ui::body(template.name).font(typography::ui_semibold()),
            ui::description(template.line),
        ]
        .spacing(2)
        .width(Length::Fill);
        if let Some(image) = template.image {
            texts = texts.push(
                ui::ellipsis(t::template_image(image))
                    .size(typography::small_size())
                    .color(p.text_tertiary),
            );
        }
        let label = match projects.making == Some(template.id) {
            true => t::CREATING.get(),
            false => t::CREATE.get(),
        };
        let buttons = row![
            ui::secondary_button(
                t::CUSTOMIZE.get(),
                free.then_some(Message::Customize(template.id))
            ),
            ui::primary_button(label, free.then_some(Message::Template(template.id))),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let icon = ui::icon(template.icon, look::TEMPLATE_ICON, p.text_secondary);
        let head = row![icon, texts]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center);
        let mut line = match narrow {
            true => column![head, buttons].spacing(metrics::GAP_ICON).into(),
            false => Element::from(
                row![head, buttons]
                    .spacing(metrics::GAP_ROW)
                    .align_y(Alignment::Center),
            ),
        };
        let form_here = projects.form.as_ref().map(|f| f.template) == Some(template.id);
        if let Some((_, failure)) = projects
            .failed
            .filter(|(id, _)| *id == template.id && !form_here)
        {
            line = column![
                line,
                ui::description(failure_text(failure)).color(p.salmon_text)
            ]
            .spacing(metrics::GAP_TIGHT)
            .into();
        }
        iced::widget::container(line)
            .padding([metrics::GAP_ICON, 0.0])
            .into()
    }

    /// The template's name; the project's name, its folder, « Créer » and « Annuler »; under
    /// them, what is wrong, else where the project goes.
    fn project_form_view(&self) -> Option<Element<'_, Message>> {
        let projects = &self.projects;
        let form = projects.form.as_ref()?;
        let template = templates::find(form.template)?;
        let p = color::palette();
        let free = projects.making.is_none() && !form.choosing;
        let ready = free && templates::valid_name(&form.name);
        let field = ui::text_field(
            t::PROJECT_NAME.get(),
            &form.name,
            free.then_some(Message::ProjectName as fn(String) -> Message),
        )
        .on_submit_maybe(ready.then_some(Message::CreateProject))
        .width(look::NAME_FIELD_WIDTH);
        let create = match projects.making.is_some() {
            true => t::CREATING.get(),
            false => t::CREATE.get(),
        };
        let line = row![
            field,
            ui::secondary_button(
                t::CHOOSE_FOLDER.get(),
                free.then_some(Message::ChooseParent)
            ),
            ui::primary_button(create, ready.then_some(Message::CreateProject)),
            ui::secondary_button(t::CANCEL.get(), free.then_some(Message::CancelProject)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(metrics::GAP_ICON);
        let failed = projects.failed.filter(|(id, _)| *id == template.id);
        let said = match failed {
            Some((_, failure)) => ui::description(failure_text(failure)).color(p.salmon_text),
            None if form.chooser_failed => {
                ui::description(t::CHOOSER_FAILED.get()).color(p.salmon_text)
            }
            None if !form.name.is_empty() && !templates::valid_name(&form.name) => {
                ui::description(t::PROJECT_NAME_RULE.get()).color(p.salmon_text)
            }
            None => ui::description(t::project_in(
                &form.parent.join(&form.name).display().to_string(),
            )),
        };
        let title = ui::body(template.name).font(typography::ui_semibold());
        Some(
            ui::card(column![title, line, said].spacing(metrics::GAP_ICON))
                .width(Length::Fill)
                .into(),
        )
    }

    /// The project made: its name and folder, its repository, and what opens it.
    fn made_view(&self) -> Option<Element<'_, Message>> {
        let projects = &self.projects;
        let made = projects.made.as_ref()?;
        let p = color::palette();
        let git = match made.git {
            Git::Done => t::GIT_DONE,
            Git::Missing => t::GIT_MISSING,
            Git::Failed => t::GIT_FAILED,
        };
        let buttons = row![
            ui::primary_button(
                t::OPEN_TERMINAL.get(),
                Some(Message::OpenProject(Opener::Terminal))
            ),
            ui::secondary_button(
                t::OPEN_FOLDER.get(),
                Some(Message::OpenProject(Opener::Folder))
            ),
            ui::secondary_button(
                t::OPEN_SANDBOX.get(),
                (crate::templates::sandbox_preset(made.template).is_some()
                    && self.sandboxes.ready())
                .then_some(Message::OpenProject(Opener::Sandbox))
            ),
            ui::secondary_button(t::CLOSE.get(), Some(Message::CloseMade)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(metrics::GAP_ICON);
        let mut lines = column![
            ui::body(t::project_made(&made.name)).font(typography::ui_semibold()),
            ui::ellipsis(made.folder.display().to_string())
                .font(typography::code())
                .size(typography::small_size()),
            ui::description(git),
            buttons,
        ]
        .spacing(metrics::GAP_ICON);
        if let Some(opener) = projects.open_failed {
            let said = match opener {
                Opener::Terminal | Opener::Sandbox => t::SHELL_FAILED,
                Opener::Folder => t::FOLDER_FAILED,
            };
            lines = lines.push(ui::description(said).color(p.salmon_text));
        }
        Some(ui::card(lines).width(Length::Fill).into())
    }
}

/// What the Lab says of a project not made.
fn failure_text(failure: Failure) -> &'static str {
    match failure {
        Failure::Name => t::PROJECT_NAME_RULE.get(),
        Failure::Exists => t::PROJECT_EXISTS.get(),
        Failure::Denied => t::PROJECT_DENIED.get(),
        Failure::Failed => t::PROJECT_FAILED.get(),
    }
}
