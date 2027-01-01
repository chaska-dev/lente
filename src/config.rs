//! Accounts and settings, and how they are stored on disk.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    language::{Language, tr},
    lock::Lock,
};

const FILE_NAME: &str = "config.json";
const DEFAULT_SUSPEND_MINUTES: u32 = 5;
const DEFAULT_LOCK_MINUTES: u32 = 15;
const FULL_VOLUME: u8 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    #[default]
    Desktop,
    Mobile,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Where the logo of the site goes on the picture of an account, or the notices on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    #[serde(alias = "top")]
    TopRight,
    BottomLeft,
    #[default]
    #[serde(alias = "bottom")]
    BottomRight,
    Hidden,
}

/// Which logo an account shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogoSource {
    /// The one its site has.
    #[default]
    Site,
    /// A picture the user chose.
    Own,
    None,
}

/// Where a dragged row lands, relative to the row under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Before,
    Into,
    After,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupStyle {
    /// A tile that opens and closes.
    #[default]
    Folder,
    /// A title between two rows of the list. It holds no accounts.
    Separator,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupColor {
    #[default]
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Orange,
}

impl GroupColor {
    /// In the order of the interface.
    pub const ALL: [Self; 6] =
        [Self::Green, Self::Cyan, Self::Blue, Self::Purple, Self::Pink, Self::Orange];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: i32,
    pub name: String,
    #[serde(default)]
    pub style: GroupStyle,
    #[serde(default)]
    pub color: GroupColor,
    /// Only folders can be closed.
    #[serde(default)]
    pub closed: bool,
}

/// One line of the account list.
#[derive(Debug, PartialEq, Eq)]
pub enum Row<'a> {
    Account(&'a Account),
    Separator(&'a Group),
    Folder {
        group: &'a Group,
        members: Vec<&'a Account>,
    },
    /// An account inside an open folder.
    Member {
        account: &'a Account,
        last: bool,
    },
}

/// How an account is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub muted: bool,
    /// From 0 to 100, the volume the site plays at.
    pub volume: u8,
}

impl Default for Sound {
    fn default() -> Self {
        Self { muted: false, volume: FULL_VOLUME }
    }
}

impl Sound {
    pub fn is_silent(self) -> bool {
        self.muted || self.volume == 0
    }

    /// Mutes, or makes sure that it is heard again.
    pub fn toggle(&mut self) {
        if self.is_silent() {
            self.muted = false;
            if self.volume == 0 {
                self.volume = FULL_VOLUME;
            }
        } else {
            self.muted = true;
        }
    }

    /// Whoever moves the volume wants to hear it.
    pub fn set_volume(&mut self, volume: u8) {
        *self = Self { muted: false, volume: volume.min(FULL_VOLUME) };
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: i32,
    pub name: String,
    pub url: Url,
    #[serde(default)]
    pub mode: ViewMode,
    /// Never suspend this account automatically.
    #[serde(default)]
    pub keep_active: bool,
    /// Announce its messages.
    #[serde(default = "yes")]
    pub notices: bool,
    /// The folder that holds this account.
    #[serde(default)]
    pub group: Option<i32>,
    #[serde(default)]
    pub logo: LogoSource,
    #[serde(default)]
    pub sound: Sound,
}

/// What the user can edit in an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountDraft {
    pub name: String,
    pub url: Url,
    pub mode: ViewMode,
    pub keep_active: bool,
    pub notices: bool,
    pub group: Option<i32>,
    pub logo: LogoSource,
}

impl Account {
    /// Name of the WebView2 profile that holds this account's cookies and storage.
    pub fn profile(&self) -> String {
        format!("account-{}", self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Minutes an account stays loaded after leaving it. Zero disables suspension.
    pub suspend_after_minutes: u32,
    /// Ids are never reused: a new account must not inherit an old session.
    next_id: i32,
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Ids of the groups and of the accounts outside folders, as the list shows them. Accounts
    /// and groups never share an id. Inside a folder, `accounts` gives the order.
    #[serde(default)]
    order: Vec<i32>,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub site_logo: Corner,
    /// Where the messages of the accounts are announced.
    #[serde(default)]
    pub notices: Corner,
    /// The notices only tell which account has something new, not who wrote nor what.
    #[serde(default)]
    pub private_notices: bool,
    /// Without it, Lente asks for no key.
    #[serde(default)]
    pub lock: Option<Lock>,
    /// Minutes without using Lente before it locks. Zero disables it.
    #[serde(default = "lock_minutes")]
    pub lock_after_minutes: u32,
    /// Look for new versions without being asked, and announce them.
    #[serde(default = "yes")]
    pub notify_updates: bool,
    /// The version whose announcement the user closed.
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn lock_minutes() -> u32 {
    DEFAULT_LOCK_MINUTES
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            suspend_after_minutes: DEFAULT_SUSPEND_MINUTES,
            next_id: 1,
            accounts: Vec::new(),
            groups: Vec::new(),
            order: Vec::new(),
            theme: Theme::default(),
            language: Language::default(),
            site_logo: Corner::default(),
            notices: Corner::default(),
            private_notices: false,
            lock: None,
            lock_after_minutes: DEFAULT_LOCK_MINUTES,
            notify_updates: true,
            skipped_version: None,
        }
    }
}

impl Config {
    /// Loads the configuration, or the defaults if there is none yet.
    ///
    /// A file that cannot be read is an error, not a reason to start over: saving
    /// on top of it would lose the user's accounts.
    pub fn load(dir: &Path) -> io::Result<Self> {
        let mut config: Self = match fs::read(dir.join(FILE_NAME)) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        // Guards against a hand-edited file.
        let ids = config.accounts.iter().map(|a| a.id).chain(config.groups.iter().map(|g| g.id));
        config.next_id = config.next_id.max(ids.max().map_or(1, |id| id + 1));
        config.repair_order();
        Ok(config)
    }

    /// Makes the order hold each row once. Files from older versions have none, and their
    /// separators held accounts.
    fn repair_order(&mut self) {
        for account in &mut self.accounts {
            account.group = account.group.filter(|id| self.groups.iter().any(|g| g.id == *id));
        }
        let mut wanted: Vec<i32> =
            self.accounts.iter().filter(|a| a.group.is_none()).map(|a| a.id).collect();
        for group in &self.groups {
            wanted.push(group.id);
            if group.style == GroupStyle::Separator {
                for account in self.accounts.iter_mut().filter(|a| a.group == Some(group.id)) {
                    account.group = None;
                    wanted.push(account.id);
                }
            }
        }
        let mut order: Vec<i32> = Vec::new();
        for id in self.order.iter().chain(&wanted) {
            if wanted.contains(id) && !order.contains(id) {
                order.push(*id);
            }
        }
        self.order = order;
    }

    /// Writes to a temporary file first, so a crash never leaves half a file.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let temporary = dir.join(format!("{FILE_NAME}.tmp"));
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temporary, dir.join(FILE_NAME))
    }

    pub fn add(&mut self, draft: AccountDraft) -> i32 {
        let id = self.new_id();
        let AccountDraft { name, url, mode, keep_active, notices, group, logo } = draft;
        let sound = Sound::default();
        self.accounts.push(Account {
            id,
            name,
            url,
            mode,
            keep_active,
            notices,
            group,
            logo,
            sound,
        });
        self.repair_order();
        id
    }

    /// The id the next account or group will get.
    pub fn next_id(&self) -> i32 {
        self.next_id
    }

    fn new_id(&mut self) -> i32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn update(&mut self, id: i32, draft: AccountDraft) {
        if let Some(account) = self.accounts.iter_mut().find(|a| a.id == id) {
            let AccountDraft { name, url, mode, keep_active, notices, group, logo } = draft;
            let sound = account.sound;
            *account = Account { id, name, url, mode, keep_active, notices, group, logo, sound };
            self.repair_order();
        }
    }

    pub fn remove(&mut self, id: i32) {
        self.accounts.retain(|a| a.id != id);
        self.repair_order();
    }

    pub fn get(&self, id: i32) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn sound_mut(&mut self, id: i32) -> Option<&mut Sound> {
        self.accounts.iter_mut().find(|a| a.id == id).map(|a| &mut a.sound)
    }

    pub fn group(&self, id: i32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Creates the group, or changes it if `id` exists. A folder gets exactly these accounts;
    /// a separator holds none.
    pub fn save_group(
        &mut self,
        id: i32,
        name: String,
        style: GroupStyle,
        color: GroupColor,
        members: &[i32],
    ) {
        let id = match self.groups.iter_mut().find(|g| g.id == id) {
            Some(group) => {
                group.name = name;
                group.style = style;
                group.color = color;
                id
            }
            None => {
                let id = self.new_id();
                self.groups.push(Group { id, name, style, color, closed: false });
                self.order.push(id);
                id
            }
        };
        let members = if style == GroupStyle::Folder { members } else { &[] };
        self.release(id, members);
        for account in self.accounts.iter_mut().filter(|a| members.contains(&a.id)) {
            account.group = Some(id);
        }
        self.repair_order();
    }

    /// Removes the group. Its accounts take its place in the list.
    pub fn remove_group(&mut self, id: i32) {
        self.release(id, &[]);
        self.groups.retain(|g| g.id != id);
        self.repair_order();
    }

    /// Takes the accounts out of a folder and leaves them right after it, except those to keep.
    fn release(&mut self, folder: i32, keep: &[i32]) {
        let mut position = self.position(folder);
        for account in &mut self.accounts {
            if account.group == Some(folder) && !keep.contains(&account.id) {
                account.group = None;
                position += 1;
                self.order.insert(position, account.id);
            }
        }
    }

    fn position(&self, id: i32) -> usize {
        self.order.iter().position(|row| *row == id).unwrap_or(self.order.len())
    }

    /// Moves a dragged row next to another one, or into it. Without a target it goes last.
    pub fn move_row(&mut self, id: i32, target: Option<i32>, place: Place) {
        if target == Some(id) {
            return;
        }
        if self.group(id).is_some() {
            // Folders do not nest: over an account in a folder, the folder counts.
            let target = target.map(|t| self.get(t).and_then(|a| a.group).unwrap_or(t));
            if target != Some(id) {
                self.place_in_order(id, target, place);
            }
            return;
        }
        let Some(from) = self.get(id).map(|account| account.group) else { return };
        let folder = |config: &Self, id| {
            config.group(id).filter(|g| g.style == GroupStyle::Folder).map(|g| g.closed)
        };
        match target {
            Some(target) if self.get(target).is_some() => {
                let around = self.get(target).and_then(|a| a.group);
                match (around, place) {
                    (None, Place::Into) => {
                        let group = self.new_id();
                        let (name, style) =
                            (tr(["Carpeta", "Folder", "Pasta"]).into(), GroupStyle::Folder);
                        let color = GroupColor::default();
                        self.groups.push(Group { id: group, name, style, color, closed: false });
                        let position = self.position(target);
                        self.order[position] = group;
                        self.set_group(target, Some(group));
                        self.set_group(id, Some(group));
                        self.place_in_accounts(id, target, Place::After);
                    }
                    (None, _) => {
                        self.set_group(id, None);
                        self.place_in_order(id, Some(target), place);
                    }
                    (group, _) => {
                        self.set_group(id, group);
                        self.place_in_accounts(id, target, place);
                    }
                }
            }
            Some(target)
                if place == Place::Into
                    || (place == Place::After && folder(self, target) == Some(false)) =>
            {
                let members =
                    || self.accounts.iter().filter(|a| a.group == Some(target) && a.id != id);
                // Right below the title of an open folder is its first place.
                let neighbor = if place == Place::After {
                    members().next().map(|a| (a.id, Place::Before))
                } else {
                    members().next_back().map(|a| (a.id, Place::After))
                };
                if folder(self, target).is_none() {
                    return;
                }
                self.set_group(id, Some(target));
                if let Some((neighbor, place)) = neighbor {
                    self.place_in_accounts(id, neighbor, place);
                }
            }
            target => {
                self.set_group(id, None);
                self.place_in_order(id, target, place);
            }
        }
        // A folder disappears when its last account leaves.
        if let Some(from) = from
            && !self.accounts.iter().any(|a| a.group == Some(from))
        {
            self.groups.retain(|g| g.id != from);
        }
        self.repair_order();
    }

    fn set_group(&mut self, id: i32, group: Option<i32>) {
        if let Some(account) = self.accounts.iter_mut().find(|a| a.id == id) {
            account.group = group;
        }
    }

    fn place_in_order(&mut self, id: i32, target: Option<i32>, place: Place) {
        self.order.retain(|row| *row != id);
        let position = match target {
            Some(target) => self.position(target) + usize::from(place != Place::Before),
            None => self.order.len(),
        };
        self.order.insert(position.min(self.order.len()), id);
    }

    fn place_in_accounts(&mut self, id: i32, neighbor: i32, place: Place) {
        let Some(from) = self.accounts.iter().position(|a| a.id == id) else { return };
        let account = self.accounts.remove(from);
        let position = self.accounts.iter().position(|a| a.id == neighbor);
        let position = position.map_or(from, |p| p + usize::from(place != Place::Before));
        self.accounts.insert(position, account);
    }

    /// The account list, from top to bottom.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut rows = Vec::new();
        for id in &self.order {
            if let Some(account) = self.get(*id) {
                rows.push(Row::Account(account));
            } else if let Some(group) = self.group(*id) {
                if group.style == GroupStyle::Separator {
                    rows.push(Row::Separator(group));
                    continue;
                }
                let members: Vec<&Account> =
                    self.accounts.iter().filter(|a| a.group == Some(group.id)).collect();
                rows.push(Row::Folder { group, members: members.clone() });
                if !group.closed {
                    let count = members.len();
                    rows.extend(
                        members.into_iter().enumerate().map(|(index, account)| Row::Member {
                            account,
                            last: index + 1 == count,
                        }),
                    );
                }
            }
        }
        rows
    }
}

/// Turns what the user typed into a web address. Only `http` and `https` are accepted.
pub fn parse_url(input: &str) -> Option<Url> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let url = if input.contains("://") {
        Url::parse(input)
    } else {
        Url::parse(&format!("https://{input}"))
    }
    .ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str) -> AccountDraft {
        AccountDraft {
            name: name.into(),
            url: parse_url("instagram.com").unwrap(),
            mode: ViewMode::Mobile,
            keep_active: true,
            notices: true,
            group: None,
            logo: LogoSource::Site,
        }
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), Config::default());
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.add(draft("Personal"));
        config.save(dir.path()).unwrap();
        config.add(draft("Trabajo"));
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
    }

    #[test]
    fn damaged_file_is_an_error_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "{ nope").unwrap();
        assert!(Config::load(dir.path()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "{ nope");
    }

    #[test]
    fn ids_are_not_reused_after_removing_and_restarting() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        let first = config.add(draft("A"));
        config.remove(first);
        config.save(dir.path()).unwrap();
        let mut config = Config::load(dir.path()).unwrap();
        assert_ne!(config.add(draft("B")), first);
    }

    #[test]
    fn update_keeps_the_id_and_the_sound() {
        let mut config = Config::default();
        let id = config.add(draft("A"));
        config.sound_mut(id).unwrap().set_volume(30);
        config.update(id, draft("B"));
        assert_eq!(config.get(id).unwrap().sound, Sound { muted: false, volume: 30 });
        assert_eq!(config.get(id).unwrap().name, "B");
        assert_eq!(config.accounts.len(), 1);
    }

    #[test]
    fn muting_keeps_the_volume() {
        let mut sound = Sound::default();
        sound.set_volume(30);
        sound.toggle();
        assert_eq!(sound, Sound { muted: true, volume: 30 });
        sound.toggle();
        assert_eq!(sound, Sound { muted: false, volume: 30 });
        sound.toggle();
        sound.set_volume(200);
        assert_eq!(sound, Sound::default());
        // Without a volume there is nothing to return to.
        sound.set_volume(0);
        assert!(sound.is_silent());
        sound.toggle();
        assert_eq!(sound, Sound::default());
    }

    #[test]
    fn a_file_from_the_first_version_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{"suspend_after_minutes":5,"next_id":2,
            "accounts":[{"id":1,"name":"A","url":"https://a.com/"}]}"#;
        fs::write(dir.path().join(FILE_NAME), old).unwrap();
        let config = Config::load(dir.path()).unwrap();
        assert_eq!(config.accounts[0].group, None);
        assert_eq!(config.accounts[0].sound, Sound::default());
        assert_eq!(
            (config.theme, config.language, config.site_logo),
            (Theme::System, Language::System, Corner::BottomRight)
        );
    }

    /// The list as text: `[folder: accounts]`, `--separator` and plain accounts.
    fn list(config: &Config) -> String {
        let mut text = String::new();
        for row in config.rows() {
            text += &match row {
                Row::Account(account) => format!("{} ", account.name),
                Row::Separator(group) => format!("--{} ", group.name),
                Row::Folder { group, members } if group.closed || members.is_empty() => {
                    format!("[{}:{}] ", group.name, members.len())
                }
                Row::Folder { group, .. } => format!("[{}: ", group.name),
                Row::Member { account, last } => {
                    format!("{}{} ", account.name, if last { "]" } else { "" })
                }
            };
        }
        text.trim_end().into()
    }

    /// Accounts A to D and the given groups.
    fn sample(groups: &[(&str, GroupStyle, &[i32])]) -> Config {
        let mut config = Config::default();
        for name in ["A", "B", "C", "D"] {
            config.add(draft(name));
        }
        for (name, style, members) in groups {
            config.save_group(0, (*name).into(), *style, GroupColor::Blue, members);
        }
        config
    }

    #[test]
    fn groups_shape_the_list() {
        let mut config =
            sample(&[("F", GroupStyle::Folder, &[1, 3]), ("S", GroupStyle::Separator, &[4])]);
        assert_eq!(list(&config), "B D [F: A C] --S");

        config.groups[0].closed = true;
        assert_eq!(list(&config), "B D [F:2] --S");

        let folder = config.groups[0].id;
        config.save_group(folder, "G".into(), GroupStyle::Folder, GroupColor::Pink, &[2]);
        config.groups[0].closed = false;
        assert_eq!(list(&config), "D [G: B] A C --S");

        config.remove_group(folder);
        assert_eq!(list(&config), "D B A C --S");
    }

    #[test]
    fn dragging_accounts() {
        let mut config = sample(&[]);
        config.move_row(4, Some(1), Place::Before);
        assert_eq!(list(&config), "D A B C");
        config.move_row(4, None, Place::After);
        assert_eq!(list(&config), "A B C D");
        config.move_row(1, Some(1), Place::Into);
        assert_eq!(list(&config), "A B C D");

        config.move_row(4, Some(2), Place::Into);
        assert_eq!(list(&config), "A [Carpeta: B D] C", "one account over another");
        let folder = config.groups[0].id;
        config.move_row(1, Some(folder), Place::After);
        assert_eq!(list(&config), "[Carpeta: A B D] C");
        config.move_row(3, Some(2), Place::Before);
        assert_eq!(list(&config), "[Carpeta: A C B D]");
        config.move_row(1, Some(4), Place::After);
        assert_eq!(list(&config), "[Carpeta: C B D A]");
        config.move_row(2, Some(folder), Place::Before);
        assert_eq!(list(&config), "B [Carpeta: C D A]");

        config.groups[0].closed = true;
        config.move_row(4, Some(folder), Place::After);
        assert_eq!(list(&config), "B [Carpeta:2] D");
        config.move_row(2, Some(folder), Place::Into);
        assert_eq!(list(&config), "[Carpeta:3] D");
    }

    #[test]
    fn a_folder_goes_with_its_last_account() {
        let mut config = sample(&[("F", GroupStyle::Folder, &[1])]);
        config.move_row(1, None, Place::After);
        assert_eq!(list(&config), "B C D A");
        assert!(config.groups.is_empty());
    }

    #[test]
    fn dragging_groups() {
        let mut config =
            sample(&[("F", GroupStyle::Folder, &[1, 2]), ("S", GroupStyle::Separator, &[])]);
        let [folder, separator] = [config.groups[0].id, config.groups[1].id];
        config.move_row(separator, Some(3), Place::Before);
        assert_eq!(list(&config), "--S C D [F: A B]");
        config.move_row(folder, Some(1), Place::Before);
        assert_eq!(list(&config), "--S C D [F: A B]", "a folder does not go into itself");
        config.move_row(folder, Some(3), Place::Before);
        assert_eq!(list(&config), "--S [F: A B] C D");
        config.move_row(separator, Some(2), Place::After);
        assert_eq!(list(&config), "[F: A B] --S C D", "separators stay out of folders");
        config.move_row(1, Some(separator), Place::After);
        assert_eq!(list(&config), "[F: B] --S A C D");
    }

    #[test]
    fn separators_of_older_files_keep_their_accounts_below() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{"suspend_after_minutes":5,"next_id":9,"site_logo":"top","accounts":[
            {"id":1,"name":"A","url":"https://a.com/","group":5},
            {"id":2,"name":"B","url":"https://a.com/"},
            {"id":3,"name":"C","url":"https://a.com/","group":6}],
            "groups":[{"id":5,"name":"S","style":"separator"},{"id":6,"name":"F"}]}"#;
        fs::write(dir.path().join(FILE_NAME), old).unwrap();
        let config = Config::load(dir.path()).unwrap();
        assert_eq!(list(&config), "B --S A [F: C]");
        assert_eq!(config.site_logo, Corner::TopRight);
    }

    #[test]
    fn urls() {
        assert_eq!(parse_url(" instagram.com ").unwrap().as_str(), "https://instagram.com/");
        assert_eq!(parse_url("http://127.0.0.1:80/x").unwrap().as_str(), "http://127.0.0.1/x");
        assert_eq!(parse_url("localhost:3000").unwrap().as_str(), "https://localhost:3000/");
        for bad in ["", "   ", "file:///C:/secret", "javascript://x", "https://", "a b"] {
            assert!(parse_url(bad).is_none(), "{bad:?} must be rejected");
        }
    }
}
