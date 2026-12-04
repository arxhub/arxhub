#[derive(Debug)]
pub struct Group {
    tabs: Vec<String>,
    selected: usize,
}

impl Group {
    fn new(id: String) -> Self {
        Self {
            tabs: vec![id],
            selected: 0,
        }
    }

    pub fn tabs(&self) -> &[String] {
        &self.tabs
    }

    pub fn active(&self) -> Option<&str> {
        self.tabs.get(self.selected).map(String::as_str)
    }

    fn remove(&mut self, index: usize) -> String {
        let id = self.tabs.remove(index);
        if index < self.selected {
            self.selected -= 1;
        } else {
            self.selected = self.selected.min(self.tabs.len().saturating_sub(1));
        }
        id
    }
}

#[derive(Debug)]
pub struct Panels {
    groups: Vec<Group>,
    recent: Vec<String>,
    active_group: usize,
}

impl Panels {
    pub fn new(note: impl Into<String>) -> Self {
        let note = note.into();
        Self {
            recent: vec![note.clone()],
            groups: vec![Group::new(note)],
            active_group: 0,
        }
    }

    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn active_group(&self) -> usize {
        self.active_group
    }

    pub fn active(&self) -> Option<&str> {
        self.groups.get(self.active_group).and_then(Group::active)
    }

    pub fn open(&mut self, id: impl Into<String>) {
        let id = id.into();
        if self.focus(&id) {
            return;
        }
        self.recent.push(id.clone());
        if let Some(group) = self.groups.get_mut(self.active_group) {
            group.selected = group.tabs.len();
            group.tabs.push(id);
        } else {
            self.groups.push(Group::new(id));
        }
    }

    pub fn focus(&mut self, id: &str) -> bool {
        let Some((group, tab)) = self.locate(id) else {
            return false;
        };
        if self.recent.last().is_none_or(|last| last != id) {
            self.recent.retain(|file| file != id);
            self.recent.push(id.to_owned());
        }
        self.active_group = group;
        self.groups[group].selected = tab;
        true
    }

    pub fn close(&mut self, id: &str) -> bool {
        let Some((group, tab)) = self.locate(id) else {
            return false;
        };
        self.recent.retain(|file| file != id);
        self.groups[group].remove(tab);
        if self.groups[group].tabs.is_empty() {
            self.groups.remove(group);
            if group < self.active_group {
                self.active_group -= 1;
            } else {
                self.active_group = self.active_group.min(self.groups.len().saturating_sub(1));
            }
        }
        true
    }

    pub fn can_split(&self) -> bool {
        self.groups.len() == 1 && self.groups[0].tabs.len() > 1
    }

    pub fn split_right(&mut self) -> bool {
        if !self.can_split() {
            return false;
        }
        let left = &mut self.groups[0];
        let id = left.remove(left.selected);
        self.groups.push(Group::new(id));
        self.active_group = 1;
        true
    }

    fn locate(&self, id: &str) -> Option<(usize, usize)> {
        self.groups.iter().enumerate().find_map(|(group, state)| {
            state
                .tabs
                .iter()
                .position(|tab| tab == id)
                .map(|tab| (group, tab))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_workbook_right_and_reopen_focuses_existing_tab() {
        let mut panels = Panels::new("note.arx");
        assert_eq!(panels.active(), Some("note.arx"));
        assert_eq!(panels.active_group(), 0);
        assert!(!panels.can_split());
        assert!(!panels.split_right());

        panels.open("workbook.arxs");
        assert_eq!(panels.groups()[0].tabs(), ["note.arx", "workbook.arxs"]);
        assert!(panels.can_split());
        assert!(panels.split_right());
        assert_eq!(panels.active_group(), 1);
        assert_eq!(panels.active(), Some("workbook.arxs"));
        assert_eq!(panels.groups()[0].tabs(), ["note.arx"]);
        assert_eq!(panels.groups()[0].active(), Some("note.arx"));
        assert_eq!(panels.groups()[1].tabs(), ["workbook.arxs"]);

        panels.open("note.arx");
        assert_eq!(panels.active_group(), 0);
        assert_eq!(panels.active(), Some("note.arx"));
        assert_eq!(panels.groups()[0].tabs(), ["note.arx"]);
        assert_eq!(panels.groups()[1].tabs(), ["workbook.arxs"]);

        panels.open("third.arx");
        assert_eq!(panels.groups()[0].tabs(), ["note.arx", "third.arx"]);
        assert!(!panels.can_split());
        assert!(!panels.split_right());
        assert!(panels.focus("workbook.arxs"));
        assert_eq!(panels.active_group(), 1);
        assert!(!panels.focus("missing.arx"));
        assert_eq!(panels.active(), Some("workbook.arxs"));
    }

    #[test]
    fn recent_files_follow_visits_without_reordering_desktop_tabs() {
        let mut p = Panels::new("one");
        p.open("two");
        p.open("three");
        p.open("one");
        assert_eq!(p.recent(), ["two", "three", "one"]);
        assert_eq!(p.groups()[0].tabs(), ["one", "two", "three"]);
        p.close("two");
        assert_eq!(p.recent(), ["three", "one"]);
    }

    #[test]
    fn closing_tabs_keeps_active_tab_or_selects_neighbor() {
        let mut panels = Panels::new("first");
        panels.open("second");
        panels.open("third");
        panels.open("fourth");
        panels.focus("second");
        assert!(!panels.close("missing"));
        assert!(panels.close("first"));
        assert_eq!(panels.active(), Some("second"));
        assert!(panels.close("second"));
        assert_eq!(panels.active(), Some("third"));
        panels.focus("fourth");
        assert!(panels.close("fourth"));
        assert_eq!(panels.active(), Some("third"));
    }

    #[test]
    fn collapses_either_empty_group_and_reopens_from_empty() {
        let mut panels = Panels::new("note.arx");
        panels.open("workbook.arxs");
        panels.split_right();
        assert!(panels.close("workbook.arxs"));
        assert_eq!(panels.active_group(), 0);
        assert_eq!(panels.active(), Some("note.arx"));
        assert_eq!(panels.groups().len(), 1);

        panels.open("workbook.arxs");
        panels.split_right();
        assert!(panels.close("note.arx"));
        assert_eq!(panels.active_group(), 0);
        assert_eq!(panels.active(), Some("workbook.arxs"));
        assert_eq!(panels.groups().len(), 1);

        assert!(panels.close("workbook.arxs"));
        assert!(panels.groups().is_empty());
        assert_eq!(panels.active(), None);
        assert!(!panels.split_right());
        panels.open("note.arx");
        assert_eq!(panels.active(), Some("note.arx"));
        assert_eq!(panels.groups()[0].tabs(), ["note.arx"]);
    }
}
