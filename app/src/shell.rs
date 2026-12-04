use crate::SectionView;
use arx_core::runtime::ServicePlugin;

const MOBILE_CAPACITY: usize = 4;

pub struct Section {
    order: u16,
    label: String,
    view: SectionView,
}

impl Section {
    pub fn new(order: u16, label: impl Into<String>, view: SectionView) -> Self {
        Self {
            order,
            label: label.into(),
            view,
        }
    }
}

pub struct SectionEntry {
    pub id: &'static str,
    pub label: String,
    pub view: SectionView,
}

pub struct Shell(Vec<SectionEntry>);

pub struct MobileSections<'a> {
    pub primary: &'a [SectionEntry],
    pub overflow: &'a [SectionEntry],
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("shell", |ctx| {
        let mut sections = ctx.contributions::<Section>()?.collect::<Vec<_>>();
        for (id, section) in &sections {
            if section.label.trim().is_empty() {
                return Err(format!("shell section has no label: {id}").into());
            }
        }
        sections.sort_by_key(|(id, section)| (section.order, *id));
        ctx.publish(Shell(
            sections
                .into_iter()
                .map(|(id, section)| SectionEntry {
                    id,
                    label: section.label.clone(),
                    view: section.view,
                })
                .collect(),
        ))
    })
    .collects::<Section>()
    .provides::<Shell>()
}

impl Shell {
    pub fn sections(&self) -> &[SectionEntry] {
        &self.0
    }

    pub fn mobile(&self) -> MobileSections<'_> {
        let (primary, overflow) = self.0.split_at(self.0.len().min(MOBILE_CAPACITY));
        MobileSections { primary, overflow }
    }

    fn lookup(&self, id: &str) -> Option<&'static str> {
        self.0
            .iter()
            .find(|section| section.id == id)
            .map(|section| section.id)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Selection {
    Changed,
    AlreadySelected,
    Unavailable,
}

pub struct Workspace {
    selected: Option<&'static str>,
    history: Vec<&'static str>,
}

impl Workspace {
    pub fn new(shell: &Shell) -> Self {
        Self {
            selected: shell.sections().first().map(|section| section.id),
            history: vec![],
        }
    }

    pub fn selected(&self) -> Option<&'static str> {
        self.selected
    }

    pub fn select(&mut self, shell: &Shell, id: &str) -> Selection {
        let Some(id) = shell.lookup(id) else {
            return Selection::Unavailable;
        };
        if self.selected == Some(id) {
            return Selection::AlreadySelected;
        }
        if let Some(previous) = self.selected.replace(id) {
            self.history.push(previous);
        }
        Selection::Changed
    }

    pub fn back(&mut self, shell: &Shell) -> bool {
        while let Some(previous) = self.history.pop() {
            if self.selected != Some(previous) && shell.lookup(previous).is_some() {
                self.selected = Some(previous);
                return true;
            }
        }
        false
    }

    pub fn reconcile(&mut self, shell: &Shell) -> bool {
        self.history.retain(|id| shell.lookup(id).is_some());
        if self.selected.is_some_and(|id| shell.lookup(id).is_some()) {
            return false;
        }
        let previous = self.selected;
        self.selected = self
            .history
            .pop()
            .or_else(|| shell.sections().first().map(|section| section.id));
        self.selected != previous
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arx_core::runtime::Runtime;

    fn provide(id: &'static str, order: u16, label: &'static str) -> ServicePlugin {
        let view = if id == "documents" {
            SectionView::Documents
        } else {
            SectionView::Settings
        };
        ServicePlugin::new(id, move |ctx| {
            ctx.contribute(id, Section::new(order, label, view))
        })
        .contributes::<Section>()
    }

    fn launch(sections: impl IntoIterator<Item = ServicePlugin>) -> Runtime {
        let plugins = std::iter::once(plugin()).chain(sections).collect();
        Runtime::launch(plugins, &["shell"]).unwrap()
    }

    fn ids(sections: &[SectionEntry]) -> Vec<&'static str> {
        sections.iter().map(|section| section.id).collect()
    }

    #[test]
    fn both_frames_share_sections_sorted_by_order_and_id() {
        let runtime = launch([
            provide("history", 50, "История"),
            provide("settings", 40, "Настройки"),
            provide("search", 20, "Найти"),
            provide("documents", 10, "Документы"),
            provide("budget", 20, "Бюджет"),
        ]);
        let shell = runtime.services().get::<Shell>().unwrap();
        assert_eq!(
            ids(shell.sections()),
            ["documents", "budget", "search", "settings", "history"]
        );
        assert_eq!(shell.sections()[1].label, "Бюджет");
        let mobile = shell.mobile();
        assert_eq!(
            ids(mobile.primary),
            ["documents", "budget", "search", "settings"]
        );
        assert_eq!(ids(mobile.overflow), ["history"]);
        assert!(mobile.overflow[0].view == SectionView::Settings);

        let runtime = launch([
            provide("documents", 10, "Документы"),
            provide("settings", 40, "Настройки"),
            provide("search", 20, "Найти"),
            provide("budget", 20, "Бюджет"),
        ]);
        let shell = runtime.services().get::<Shell>().unwrap();
        assert_eq!(ids(shell.mobile().primary), ids(shell.sections()));
        assert!(shell.mobile().overflow.is_empty());
    }

    #[test]
    fn back_and_reconcile_keep_available_history_across_compositions() {
        let full = launch([
            provide("documents", 10, "Документы"),
            provide("budget", 20, "Бюджет"),
            provide("settings", 40, "Настройки"),
        ]);
        let full = full.services().get::<Shell>().unwrap();
        let mut workspace = Workspace::new(full);
        assert_eq!(workspace.selected(), Some("documents"));
        assert_eq!(workspace.select(full, "budget"), Selection::Changed);
        assert_eq!(workspace.select(full, "settings"), Selection::Changed);
        assert_eq!(
            workspace.select(full, "settings"),
            Selection::AlreadySelected
        );
        assert_eq!(workspace.select(full, "missing"), Selection::Unavailable);

        let reduced = launch([
            provide("documents", 10, "Документы"),
            provide("budget", 20, "Бюджет"),
        ]);
        let reduced = reduced.services().get::<Shell>().unwrap();
        assert!(workspace.reconcile(reduced));
        assert_eq!(workspace.selected(), Some("budget"));
        assert!(workspace.back(reduced));
        assert_eq!(workspace.selected(), Some("documents"));
        assert!(!workspace.back(reduced));
        assert!(!workspace.reconcile(full));
        assert_eq!(workspace.select(full, "settings"), Selection::Changed);
    }

    #[test]
    fn empty_shell_and_failed_provider_do_not_create_routes() {
        let failed = ServicePlugin::new("optional-settings", |ctx| {
            ctx.contribute(
                "settings",
                Section::new(40, "Настройки", SectionView::Settings),
            )?;
            Err("fixture startup failure".into())
        })
        .contributes::<Section>();
        let runtime = launch([failed]);
        assert_eq!(runtime.failures().len(), 1);
        let empty = runtime.services().get::<Shell>().unwrap();
        assert!(empty.sections().is_empty());
        assert!(empty.mobile().primary.is_empty());
        let mut workspace = Workspace::new(empty);
        assert_eq!(workspace.selected(), None);
        assert!(!workspace.back(empty));
        assert_eq!(workspace.select(empty, "settings"), Selection::Unavailable);

        let ready = launch([provide("documents", 10, "Документы")]);
        let ready = ready.services().get::<Shell>().unwrap();
        assert!(workspace.reconcile(ready));
        assert_eq!(workspace.selected(), Some("documents"));
        assert!(workspace.reconcile(empty));
        assert_eq!(workspace.selected(), None);
    }

    #[test]
    fn shell_rejects_a_section_without_a_label() {
        let outcome = Runtime::launch(vec![plugin(), provide("unlabelled", 10, " ")], &["shell"]);
        let failure = outcome.err().unwrap();
        assert_eq!(failure.plugin, "shell");
        assert!(failure.cause.to_string().contains("unlabelled"));
    }
}
