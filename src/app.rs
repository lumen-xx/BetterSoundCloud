//! The app's state and everything that can happen to it.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::animation::{Animation, Easing};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::operation::AbsoluteOffset;
use iced::widget::{Id, operation};
use iced::{Size, Subscription, Task, event, mouse, window};

use crate::api::auth::Credentials;
use crate::api::model::{Comment, Details, Waiting};
use crate::api::model::{Page as Batch, Playlist, Track, User};
use crate::api::relay::Relay;
use crate::api::{self, Audio, Client, Error};
use crate::art::{self, Art, Gallery};
use crate::backend::Backend;
use crate::lyrics::{self, Lyrics};
use crate::media::{Command, MediaKeys};
use crate::native;
use crate::player::{Phase, Player, Signal};
use crate::store::{self, Accent, Backdrop, Equalizer, Palette, Scene, Secrets, Settings};
use crate::updater::{self, Update};
use crate::widgets::rail::Reach;
use crate::widgets::waveform::{self, Peaks, Peek};
use crate::{demo, local};

pub const SEARCH: &str = "search";
pub const FILTER: &str = "filter";
pub const GENRES: [&str; 5] = ["Ambient", "Electronic", "House", "Lo-fi", "Indie"];
const TICK: Duration = Duration::from_millis(100);
const MAX_FAILURES: u32 = 3;
/// Steps of a waveform; enough for the widest window.
const PEAKS: usize = 1600;
const KEPT_HISTORY: usize = 100;

fn motion(on: bool, millis: u64) -> Animation<bool> {
    Animation::new(on)
        .duration(Duration::from_millis(millis))
        .easing(Easing::EaseOutCubic)
}

/// A song on its way to the queue.
#[derive(Debug, Clone)]
pub struct Dragged {
    pub track: Track,
    /// Its place, if it is moved within the queue.
    pub from: Option<usize>,
    pub at: iced::Point,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Likes,
    Discover,
    Library,
    Playlists,
    Recent,
    Downloads,
    Playlist(String),
    Song(String),
    Search,
    Profile,
    Settings,
}

/// What the search shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Find {
    #[default]
    Songs,
    Playlists,
    Albums,
}

#[derive(Debug, Clone, Default)]
pub enum Remote<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Remote<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    fn needs_load(&self) -> bool {
        matches!(self, Self::Idle | Self::Failed(_))
    }
}

impl<T> From<Result<T, Error>> for Remote<T> {
    fn from(result: Result<T, Error>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(error) => Self::Failed(error.to_string()),
        }
    }
}

#[allow(clippy::large_enum_variant, reason = "there is only one")]
#[derive(Debug, Clone, Default)]
pub enum Session {
    #[default]
    SignedOut,
    Connecting,
    /// The sign-in is fine, but SoundCloud can't be reached.
    Unreachable(String),
    SignedIn(User),
}

/// One row of covers on the Discover page.
#[derive(Debug, Clone)]
pub struct Shelf {
    pub title: String,
    pub tracks: Remote<Vec<Track>>,
}

/// The list a track was clicked in; it becomes the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum List {
    Likes,
    Results,
    Downloads,
    Recent,
    Mine,
    Playlist(String),
    Shelf(usize),
    /// A song that was opened, and the ones like it.
    Song(String),
}

/// What the page about a song shows.
#[derive(Debug, Clone)]
pub struct Song {
    /// The song itself, then similar ones: played from here, the music goes on with those.
    pub list: Vec<Track>,
    pub details: Remote<Details>,
    pub comments: Remote<Vec<Comment>>,
    pub comments_next: Option<String>,
    /// The whole text of the artist is shown.
    pub unfolded: bool,
}

impl Song {
    pub fn track(&self) -> &Track {
        &self.list[0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Lyrics,
    Queue,
}

#[allow(clippy::large_enum_variant, reason = "at most one is open")]
#[derive(Debug, Clone)]
pub enum Popup {
    Track(Track, Option<Playlist>),
    Rename(Playlist, String),
    /// With the display name being typed.
    Profile(String),
}

#[allow(clippy::large_enum_variant, reason = "messages are short-lived")]
/// What came of a click on "Sync now".
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Syncing {
    #[default]
    Idle,
    Busy(Instant),
    Done,
    /// The server still holds changes back.
    Late,
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Frame(Instant),
    Opened(window::Id),
    Resized(Size),
    #[cfg(target_os = "windows")]
    NativeWindow(usize),
    Focused,
    DragWindow,
    ZoomWindow,
    Key(Key, keyboard::Modifiers),
    Quiet,

    Go(Page),
    Back,
    Forward,
    ToggleNowPlaying,
    ShowPanel(Panel),
    Popup(Popup),
    ClosePopup,
    /// Where the mouse was pressed; menus open there.
    Pressed(iced::Point),
    /// The song menu shows the playlists to add to.
    MenuPlaylists(bool),
    /// The next songs beside the pages.
    /// Opens the page about a song.
    OpenSong(Track),
    SongInfo(String, Result<(Track, Details), Error>),
    SongSimilar(String, Result<Vec<Track>, Error>),
    Comments(String, Result<Batch<Comment>, Error>),
    MoreComments,
    CommentsMore(String, Result<Batch<Comment>, Error>),
    UnfoldAbout,
    /// Moves to a moment of the playing song, in seconds.
    JumpTo(f64),
    ToggleQueue,
    /// Fetches everything from SoundCloud again.
    Reload,
    /// A quiet second look at the likes.
    LikesAgain,
    LikesSeen(Result<Batch<Track>, Error>),
    /// Sends the waiting changes again if asked to, and hears how many there are.
    SyncCheck,
    SyncNow,
    SyncTried(Result<Waiting, Error>),
    Synced(Result<Waiting, Error>),
    Find(Find),
    Found(u64, Result<Vec<Playlist>, Error>),
    QueueScrolled(bool, f32),
    Unqueue(usize),
    /// A song is picked up, with its place if it is in the queue already.
    Drag(Track, Option<usize>, iced::Point),
    DragMoved(iced::Point),
    Dropped,
    /// The mouse is over the waveform in the bar.
    Peek(Option<Peek>),

    ToggleSidebar,
    Scene(Scene),
    ScenePerSong(bool),
    Backdrop(Backdrop),
    Palette(Palette),
    Accent(Accent),
    /// The close button on macOS: the window goes, the music stays.
    HideApp,
    Minimize,
    FullScreen,
    ToggleScenes,
    /// Moves a shelf of covers left (-1) or right (1).
    Slide(usize, f32),

    SignIn,
    KeyForm,
    ClientId(String),
    ClientSecret(String),
    Connect,
    CancelConnect,
    Reconnect,
    Connected(Result<User, Error>),
    Disconnect,
    Disconnected,
    Me(Result<User, Error>),

    Likes(Result<Batch<Track>, Error>),
    MoreLikes,
    Scrolled(Reach),
    /// Moves the page to an offset, from its scrollbar.
    ScrollTo(f32),
    LikesMore(Result<Batch<Track>, Error>),
    Playlists(Result<Vec<Playlist>, Error>),
    PlaylistTracks(String, Result<Vec<Track>, Error>),
    Recent(Result<Vec<Track>, Error>),
    Mine(Result<Vec<Track>, Error>),
    ShelfTracks(u64, usize, Result<Vec<Track>, Error>),
    Query(String),
    Search,
    Results(u64, Result<Batch<Track>, Error>),
    MoreResults,
    ResultsMore(u64, Result<Batch<Track>, Error>),
    Refresh,

    Play(List, usize),
    PlayAll(List, bool),
    /// The song to begin a shuffle with, for the click with this number.
    ShuffleFrom(u64, List, String),
    /// Shows only the songs of the open list with these words.
    Filter(String),
    PlayNext(Track),
    Toggle,
    Next,
    Previous,
    Jump(usize),
    SeekDrag(f64),
    SeekEnd,
    SeekTo(f64),
    Volume(f64),
    VolumeEnd,
    Mute,
    Shuffle,
    Repeat,
    Fetched(String, Result<Audio, Error>),
    Loaded(u64, Result<Option<f64>, String>),
    Autoplay(u64, Result<Vec<Track>, Error>),
    LyricsReady(String, Lyrics),
    Artwork(art::Key, Option<Art>),
    Peaks(String, Option<Peaks>),
    /// SoundCloud's own waveform of a song, or none.
    Shape(Track, Option<Peaks>),
    /// The waveform of a song that isn't playing is dragged, then let go.
    Aim(String, f64),
    AimEnd,
    /// Plays a song from this second.
    PlayAt(String, f64),
    /// The mouse is on a comment's picture along the waveform.
    Point(Option<usize>),

    Like(Track),
    LikeDone(Track, bool, Result<(), Error>),
    PlaylistName(String),
    CreatePlaylist(Option<Track>),
    PlaylistCreated(Option<Track>, Result<Playlist, Error>),
    SetInPlaylist(Playlist, Track, bool),
    PlaylistEdited(String, bool, Result<(), Error>),
    RenameText(String),
    RenameSave,
    Renamed(String, String, Result<(), Error>),

    ProfileName(String),
    ProfileSave,
    ProfileSaved(Result<(), Error>),
    ChoosePicture,
    PictureChosen(Option<Vec<u8>>),

    Import,
    ImportFiles(Vec<PathBuf>),
    Imported(Result<usize, String>),
    Scanned(Vec<Track>),
    OpenFolder,
    ChooseFolder,
    FolderChosen(Option<PathBuf>),
    OpenLink(String),

    Crossfade(f64),
    Normalize(bool),
    Equalizer(Equalizer),
    LyricsOn(bool),
    AutoplayOn(bool),
    UpdatesOn(bool),
    CheckUpdate,
    UpdateChecked(Result<Option<Update>, String>),
    InstallUpdate,
    UpdateInstalled(Result<PathBuf, String>),
    Relaunch,

    Tour(usize),
    Shot(usize, window::Screenshot),
}

pub struct App {
    pub window: Option<window::Id>,
    pub size: Size,
    pub now: Instant,
    pub settings: Settings,
    pub credentials: Credentials,
    secrets: Secrets,
    http: reqwest::Client,
    pub backend: Backend,
    pub session: Session,
    connecting: Option<iced::task::Handle>,
    /// The fields for an own API key are open.
    pub key_form: bool,

    pub page: Page,
    pub back: Vec<Page>,
    pub forward: Vec<Page>,
    pub popup: Option<Popup>,
    pub pressed: iced::Point,
    pub menu_at: iced::Point,
    pub menu_playlists: bool,
    /// The new page fading in.
    pub turn: Animation<bool>,
    pub side: Animation<bool>,
    pub queue_side: Animation<bool>,
    /// How far the queue is scrolled, beside the pages and in the big player.
    queue_offsets: [f32; 2],
    pub dragged: Option<Dragged>,
    pub peek: Option<Peek>,
    kept: KeptPlace,
    /// What hasn't reached SoundCloud yet, and when to ask again.
    pub sync: Option<Waiting>,
    sync_due: Option<Instant>,
    pub syncing: Syncing,
    pub filter: String,
    shuffle_round: u64,
    /// How often the likes are looked at again after loading them.
    looks: u8,
    pub find: Find,
    pub found: Remote<Vec<Playlist>>,
    /// Playlists of others that were found.
    known: HashMap<String, Playlist>,
    pub songs: HashMap<String, Song>,
    loading_comments: bool,
    pub pop: Animation<bool>,
    /// A shelf being scrolled, and how far it still has to go.
    glide: Option<(usize, f32)>,

    pub likes: Remote<Vec<Track>>,
    pub likes_next: Option<String>,
    pub liked: HashSet<String>,
    pub playlists: Remote<Vec<Playlist>>,
    pub playlist_tracks: HashMap<String, Remote<Vec<Track>>>,
    pub playlist_name: String,
    pub recent: Remote<Vec<Track>>,
    pub mine: Remote<Vec<Track>>,
    pub downloads: Vec<Track>,
    pub shelves: Vec<Shelf>,
    shelf_round: u64,
    pub query: String,
    pub searched: String,
    pub results: Remote<Vec<Track>>,
    pub results_next: Option<String>,
    search_round: u64,
    loading_more: bool,
    loading_likes: bool,
    /// Loading the next songs of a list failed; it is not tried again by itself.
    pub more_failed: bool,
    /// All likes are being loaded, to shuffle them.
    all_likes: bool,
    /// The list the queue was made from.
    playing_from: Option<List>,
    /// How far the page is scrolled.
    pub reach: Reach,

    pub player: Player,
    failures: u32,
    pub dragging: Option<f64>,
    muted: Option<f64>,
    media: Option<MediaKeys>,

    pub gallery: Gallery,
    pub open: Animation<bool>,
    pub panel: Option<Panel>,
    pub lyrics: Lyrics,
    /// Where the lyrics are scrolled to, easing towards the current line.
    pub scroll: f32,
    /// The time of the moving shapes; it runs faster while the music is loud.
    pub flow: crate::widgets::blobs::Flow,
    pub scene_menu: bool,
    pub scene_from: Scene,
    pub scene_fade: Animation<bool>,
    peaks: Vec<(String, Peaks)>,
    /// Songs whose waveform is on its way.
    shaping: HashSet<String>,
    pub aimed: Option<(String, f64)>,
    pub pointed: Option<usize>,
    /// The cover being faded out, and how far that is.
    pub previous_art: Option<Art>,
    pub art_fade: Animation<bool>,
    pub toast: Option<(String, Instant)>,
    pub update: updater::State,
    pub tour: Option<PathBuf>,
}

pub struct Launch {
    pub demo: bool,
    /// Where to save README screenshots.
    pub tour: Option<PathBuf>,
}

/// What was written down last about the queue and the place in the song.
struct KeptPlace {
    at: Instant,
    queue: u64,
    urn: String,
    seconds: f64,
}

impl Default for KeptPlace {
    fn default() -> Self {
        Self {
            at: Instant::now(),
            queue: 0,
            urn: String::new(),
            seconds: 0.0,
        }
    }
}

fn fade_in() -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(900))
        .easing(Easing::EaseInOut)
        .go(true, Instant::now())
}

impl App {
    pub fn new(launch: &Launch) -> (Self, Task<Message>) {
        let settings = if launch.demo {
            Settings::default()
        } else {
            Settings::load()
        };
        let secrets = if launch.demo {
            Secrets::default()
        } else {
            Secrets::load()
        };
        let http = api::http_client();
        let backend = match &secrets {
            _ if launch.demo => Backend::Demo,
            Secrets {
                relay: Some(session),
                ..
            } => Backend::Relay(relay(Some(session.clone()))),
            Secrets {
                credentials: Some(credentials),
                tokens: Some(_),
                ..
            } => Backend::SoundCloud(client(credentials.clone(), &secrets)),
            _ => Backend::None,
        };
        let now = Instant::now();
        let mut app = Self {
            window: None,
            size: crate::WINDOW_SIZE,
            now,
            player: Player::new(&settings, launch.tour.is_some()),
            turn: motion(true, 320),
            side: motion(settings.sidebar, 300),
            queue_side: motion(false, 260),
            queue_offsets: [0.0; 2],
            dragged: None,
            peek: None,
            kept: KeptPlace::default(),
            sync: None,
            sync_due: None,
            syncing: Syncing::default(),
            filter: String::new(),
            shuffle_round: 0,
            looks: 0,
            find: Find::default(),
            found: Remote::Idle,
            known: HashMap::new(),
            songs: HashMap::new(),
            loading_comments: false,
            pop: motion(true, 260),
            glide: None,
            scene_menu: false,
            scene_from: settings.scene,
            scene_fade: motion(true, 900),
            peaks: Vec::new(),
            shaping: HashSet::new(),
            aimed: None,
            pointed: None,
            key_form: false,
            settings,
            credentials: secrets.credentials.clone().unwrap_or_default(),
            secrets,
            http,
            backend,
            session: Session::SignedOut,
            connecting: None,
            page: Page::Discover,
            back: Vec::new(),
            forward: Vec::new(),
            popup: None,
            pressed: iced::Point::ORIGIN,
            menu_at: iced::Point::ORIGIN,
            menu_playlists: false,
            likes: Remote::Idle,
            likes_next: None,
            liked: HashSet::new(),
            playlists: Remote::Idle,
            playlist_tracks: HashMap::new(),
            playlist_name: String::new(),
            recent: Remote::Idle,
            mine: Remote::Idle,
            downloads: Vec::new(),
            shelves: Vec::new(),
            shelf_round: 0,
            query: String::new(),
            searched: String::new(),
            results: Remote::Idle,
            results_next: None,
            search_round: 0,
            loading_more: false,
            loading_likes: false,
            more_failed: false,
            all_likes: false,
            playing_from: None,
            reach: Reach::default(),
            failures: 0,
            dragging: None,
            muted: None,
            media: None,
            gallery: Gallery::default(),
            open: motion(false, 460),
            panel: None,
            lyrics: Lyrics::Off,
            scroll: 0.0,
            flow: crate::widgets::blobs::Flow::default(),
            previous_art: None,
            art_fade: Animation::new(true)
                .duration(Duration::from_millis(900))
                .easing(Easing::EaseInOut),
            toast: None,
            update: updater::State::Unknown,
            tour: launch.tour.clone(),
        };
        let mut tasks = vec![app.scan()];
        if !launch.demo {
            tasks.push(app.restore(store::Session::load(), &store::Place::load()));
        }
        if !matches!(app.backend, Backend::None) {
            tasks.push(app.update(Message::Reconnect));
        }
        if app.settings.check_updates && !launch.demo {
            tasks.push(Task::done(Message::CheckUpdate));
        }
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        match self
            .player
            .queue
            .current()
            .filter(|_| self.player.phase == Phase::Playing)
        {
            Some(track) => format!("{} – {}", track.title, track.artist()),
            None => "BetterSoundCloud".into(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            iced::time::every(TICK).map(|_| Message::Tick),
            window::open_events().map(Message::Opened),
            event::listen_with(|event, status, _| heard(event, status)),
        ];
        if cfg!(target_os = "macos") {
            all.push(window::close_requests().map(|_| Message::HideApp));
        }
        let moving = [
            &self.open,
            &self.turn,
            &self.side,
            &self.queue_side,
            &self.pop,
            &self.art_fade,
        ]
        .iter()
        .any(|animation| animation.is_animating(self.now));
        if self.open.value()
            || moving
            || self.dragged.is_some()
            || self.glide.is_some()
            || self.toast.is_some()
            || matches!(self.syncing, Syncing::Busy(_))
        {
            all.push(window::frames().map(Message::Frame));
        }
        Subscription::batch(all)
    }

    pub fn user(&self) -> Option<&User> {
        match &self.session {
            Session::SignedIn(user) => Some(user),
            _ => None,
        }
    }

    pub fn list(&self, list: &List) -> &[Track] {
        match list {
            List::Likes => self.likes.ready().map(Vec::as_slice),
            List::Results => self.results.ready().map(Vec::as_slice),
            List::Downloads => Some(self.downloads.as_slice()),
            List::Recent => self.recent.ready().map(Vec::as_slice),
            List::Mine => self.mine.ready().map(Vec::as_slice),
            List::Playlist(urn) => self
                .playlist_tracks
                .get(urn)
                .and_then(Remote::ready)
                .map(Vec::as_slice),
            List::Shelf(index) => self
                .shelves
                .get(*index)
                .and_then(|shelf| shelf.tracks.ready())
                .map(Vec::as_slice),
            List::Song(urn) => self.songs.get(urn).map(|song| song.list.as_slice()),
        }
        .unwrap_or_default()
    }

    /// Which of these entries fit the filter, the closest first.
    pub fn found<'a, T>(
        &self,
        entries: impl IntoIterator<Item = T>,
        texts: impl Fn(&T) -> [&'a str; 2],
    ) -> Vec<T> {
        let typed = self.filter.trim().to_lowercase();
        let entries = entries.into_iter();
        if typed.is_empty() {
            return entries.collect();
        }
        let mut found: Vec<_> = entries
            .filter_map(|entry| {
                let text = texts(&entry).join("\n").to_lowercase();
                Some((crate::fuzzy::distance(&typed, &text)?, entry))
            })
            .collect();
        // Equally close ones keep their order.
        found.sort_by_key(|(far, _)| *far);
        found.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Which songs of a list fit the filter.
    pub fn matches(&self, list: &List) -> Vec<usize> {
        let songs = self.list(list).iter().enumerate();
        let found = self.found(songs, |(_, track)| [&track.title, track.artist()]);
        found.into_iter().map(|(at, _)| at).collect()
    }

    pub fn playlist(&self, urn: &str) -> Option<&Playlist> {
        self.playlists
            .ready()?
            .iter()
            .find(|playlist| playlist.urn == urn)
    }

    /// A playlist of the user, or one that was found.
    pub fn any_playlist(&self, urn: &str) -> Option<&Playlist> {
        self.playlist(urn).or_else(|| self.known.get(urn))
    }

    pub fn current_art(&self) -> Option<&Art> {
        self.gallery
            .get(self.player.queue.current()?.artwork(), art::Size::Large)
    }

    /// The waveform of a song, once it is known.
    pub fn peaks(&self, urn: &str) -> Option<&Peaks> {
        self.peaks
            .iter()
            .find_map(|(of, peaks)| (of == urn).then_some(peaks))
    }

    pub fn can_edit_profile(&self) -> bool {
        matches!(self.backend, Backend::Relay(_) | Backend::Demo)
    }

    /// The seconds shown on the timeline, following the handle while it is dragged.
    pub fn position(&self) -> f64 {
        self.dragging.unwrap_or_else(|| self.player.position())
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn go(&mut self, page: Page) -> Task<Message> {
        self.pointed = None;
        self.aimed = None;
        if self.page == page {
            return self.arrive();
        }
        let old = std::mem::replace(&mut self.page, page);
        self.forward.clear();
        let task = self.turn();
        self.back.push(old);
        task
    }

    /// Fades to the page that was just set.
    fn turn(&mut self) -> Task<Message> {
        self.now = Instant::now();
        self.turn = motion(false, 320).go(true, self.now);
        self.glide = None;
        self.filter.clear();
        let top = self.scroll_up();
        Task::batch([top, self.arrive()])
    }

    fn scroll_up(&mut self) -> Task<Message> {
        self.reach.offset = 0.0;
        self.more_failed = false;
        operation::scroll_to(
            Id::new(crate::views::PAGE),
            AbsoluteOffset {
                x: None,
                y: Some(0.0),
            },
        )
    }

    /// The songs of a long list that are on the screen or close to it.
    /// Lyrics only show for songs that have them.
    pub fn shown_panel(&self) -> Option<Panel> {
        self.panel
            .filter(|panel| *panel != Panel::Lyrics || self.has_lyrics())
    }

    pub fn has_lyrics(&self) -> bool {
        match self.lyrics {
            Lyrics::Synced(_) | Lyrics::Plain(_) => true,
            // Keeps the panel from closing and opening between two songs.
            Lyrics::Loading => self.panel == Some(Panel::Lyrics),
            Lyrics::Off | Lyrics::Missing | Lyrics::Failed => false,
        }
    }

    /// Whether the open menu belongs to this song. Of the same song in the queue and on the page,
    /// only the one that was clicked counts.
    pub fn menu_is_for(&self, track: &Track, in_queue: bool) -> bool {
        let clicked = |list: iced::Rectangle| list.contains(self.menu_at);
        matches!(&self.popup, Some(Popup::Track(of, _)) if of.urn == track.urn)
            && crate::views::queue::list_bounds(self).is_some_and(clicked) == in_queue
    }

    pub fn queue_offset(&self) -> f32 {
        self.queue_offsets[usize::from(self.open.value())]
    }

    fn queue_covers(&mut self) -> Task<Message> {
        if crate::views::queue::list_bounds(self).is_none() {
            return Task::none();
        }
        let near = crate::views::queue::near(self);
        let coming = self.player.queue.upcoming();
        let coming = coming.skip(near.start).take(near.len());
        let coming: Vec<_> = coming.map(|(_, track)| track.clone()).collect();
        self.covers(&coming)
    }

    pub fn rows_near(&self, count: usize) -> std::ops::Range<usize> {
        const AROUND: usize = 14;
        const HEADER: f32 = 200.0;
        let shown = (self.size.height / crate::views::ROW).ceil() as usize + 2 * AROUND;
        let first = ((self.reach.offset - HEADER).max(0.0) / crate::views::ROW) as usize;
        let first = first
            .saturating_sub(AROUND)
            .min(count.saturating_sub(shown));
        first..(first + shown).min(count)
    }

    fn covers_near(&mut self) -> Task<Message> {
        let list = match &self.page {
            Page::Likes => List::Likes,
            Page::Search => List::Results,
            Page::Recent => List::Recent,
            Page::Downloads => List::Downloads,
            Page::Profile => List::Mine,
            Page::Playlist(urn) => List::Playlist(urn.clone()),
            Page::Discover | Page::Library | Page::Playlists | Page::Song(_) | Page::Settings => {
                return Task::none();
            }
        };
        let tracks = self.list(&list);
        let found = self.matches(&list);
        let near = &found[self.rows_near(found.len())];
        let near: Vec<_> = near.iter().map(|&at| tracks[at].clone()).collect();
        self.covers(&near)
    }

    /// Shuffling the likes covers all of them, so the ones not loaded yet are fetched.
    fn shuffle_all(&mut self) -> Task<Message> {
        self.all_likes = self.player.queue.shuffle
            && self.playing_from == Some(List::Likes)
            && self.likes_next.is_some();
        match self.all_likes {
            true => self.update(Message::MoreLikes),
            false => Task::none(),
        }
    }

    /// Loads what the page now showing needs.
    fn arrive(&mut self) -> Task<Message> {
        self.popup = None;
        if self.open.value() {
            self.open.go_mut(false, Instant::now());
        }
        let page = self.page.clone();
        if matches!(page, Page::Downloads) {
            return self.scan();
        }
        if self.user().is_none() {
            return Task::none();
        }
        let mut tasks = Vec::new();
        if matches!(page, Page::Likes | Page::Library) && self.likes.needs_load() {
            tasks.push(self.load_likes());
        }
        if matches!(page, Page::Playlists | Page::Library) && self.playlists.needs_load() {
            tasks.push(self.load_playlists());
        }
        if matches!(page, Page::Recent | Page::Library) && self.recent.needs_load() {
            tasks.push(self.load_recent());
        }
        if page == Page::Profile && self.mine.needs_load() {
            self.mine = Remote::Loading;
            tasks.push(Task::perform(
                self.backend.clone().my_tracks(),
                Message::Mine,
            ));
        }
        if let Page::Song(urn) = &page
            && let Some(song) = self.songs.get(urn)
            && song.comments.needs_load()
        {
            tasks.push(self.load_song(urn.clone()));
        }
        if let Page::Playlist(urn) = page {
            let tracks = self.playlist_tracks.get(&urn);
            if tracks.is_none_or(Remote::needs_load) {
                tasks.push(self.load_playlist(urn));
            }
        }
        Task::batch(tasks)
    }

    // Loading

    fn load_likes(&mut self) -> Task<Message> {
        self.likes = Remote::Loading;
        self.looks = 0;
        Task::perform(self.backend.clone().likes(), Message::Likes)
    }

    /// The server may just be fetching new likes from SoundCloud.
    fn look_again(&mut self, refreshing: bool) -> Task<Message> {
        const LOOKS: u8 = 6;
        if !refreshing || self.looks >= LOOKS {
            return Task::none();
        }
        self.looks += 1;
        Task::perform(tokio::time::sleep(Duration::from_secs(8)), |()| {
            Message::LikesAgain
        })
    }

    /// Playlists are only searched once their tab is open.
    fn find_playlists(&mut self) -> Task<Message> {
        if self.find == Find::Songs || !self.found.needs_load() || self.searched.is_empty() {
            return Task::none();
        }
        self.found = Remote::Loading;
        let round = self.search_round;
        let search = self.backend.clone().search_playlists(self.searched.clone());
        Task::perform(search, move |result| Message::Found(round, result))
    }

    fn load_playlists(&mut self) -> Task<Message> {
        self.playlists = Remote::Loading;
        Task::perform(self.backend.clone().playlists(), Message::Playlists)
    }

    fn load_recent(&mut self) -> Task<Message> {
        self.recent = Remote::Loading;
        Task::perform(self.backend.clone().recent(), Message::Recent)
    }

    fn load_song(&mut self, urn: String) -> Task<Message> {
        let Some(song) = self.songs.get_mut(&urn) else {
            return Task::none();
        };
        song.comments = Remote::Loading;
        song.comments_next = None;
        if song.details.needs_load() {
            song.details = Remote::Loading;
        }
        self.loading_comments = false;
        let art = song.track().artwork().map(str::to_owned);
        let track = song.track().clone();
        // Lists may leave it out; then it comes with the song's details.
        let shape = match track.waveform_url {
            Some(_) => self.shape(track),
            None => Task::none(),
        };
        let backend = || self.backend.clone();
        let (info, similar, comments) = (urn.clone(), urn.clone(), urn.clone());
        let load = [
            Task::perform(backend().song(urn.clone()), move |result| {
                Message::SongInfo(info.clone(), result)
            }),
            Task::perform(backend().related(urn.clone()), move |result| {
                Message::SongSimilar(similar.clone(), result)
            }),
            Task::perform(backend().comments(urn), move |result| {
                Message::Comments(comments.clone(), result)
            }),
        ];
        let art = self.artwork([art], art::Size::Large);
        Task::batch(load.into_iter().chain([art, shape]))
    }

    /// Gets the waveform of a song, from SoundCloud or else from its audio.
    fn shape(&mut self, track: Track) -> Task<Message> {
        if self.peaks(&track.urn).is_some() || !self.shaping.insert(track.urn.clone()) {
            return Task::none();
        }
        let http = self.http.clone();
        let url = track.waveform_url.clone();
        Task::perform(
            async move { waveform::ready_made(http, url?).await },
            move |peaks| Message::Shape(track.clone(), peaks),
        )
    }

    fn faces(&mut self, comments: &[Comment]) -> Task<Message> {
        let faces: Vec<_> = comments
            .iter()
            .map(|comment| comment.user.avatar_url.clone())
            .collect();
        self.artwork(faces, art::Size::Small)
    }

    fn load_playlist(&mut self, urn: String) -> Task<Message> {
        self.playlist_tracks.insert(urn.clone(), Remote::Loading);
        Task::perform(
            self.backend.clone().playlist_tracks(urn.clone()),
            move |result| Message::PlaylistTracks(urn.clone(), result),
        )
    }

    /// The Discover page: news from followed artists, music like the latest like, and genres.
    fn load_shelves(&mut self) -> Task<Message> {
        self.shelf_round += 1;
        let round = self.shelf_round;
        let backend = || self.backend.clone();
        let mut shelves = Vec::new();
        let mut tasks = Vec::new();
        let mut add = |title: String, task: Task<Result<Vec<Track>, Error>>| {
            let index = shelves.len();
            shelves.push(Shelf {
                title,
                tracks: Remote::Loading,
            });
            tasks.push(task.map(move |result| Message::ShelfTracks(round, index, result)));
        };
        add(
            "New from people you follow".into(),
            Task::perform(backend().feed(), |result| result),
        );
        if let Some(track) = self.likes.ready().and_then(|likes| likes.first()) {
            let title = format!("Because you liked {}", track.title);
            add(
                title,
                Task::perform(backend().related(track.urn.clone()), |result| result),
            );
        }
        for genre in GENRES {
            add(
                genre.into(),
                Task::perform(backend().genre(genre.into()), |result| result),
            );
        }
        self.shelves = shelves;
        Task::batch(tasks)
    }

    fn scan(&self) -> Task<Message> {
        let folder = self.settings.music_dir.clone();
        if matches!(self.backend, Backend::Demo) {
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || local::scan(&folder))
                    .await
                    .unwrap_or_default()
            },
            Message::Scanned,
        )
    }

    fn artwork(
        &mut self,
        urls: impl IntoIterator<Item = Option<String>>,
        size: art::Size,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        for url in urls.into_iter().flatten() {
            let key = (url, size);
            if self.gallery.wants(&key) {
                let done = key.clone();
                tasks.push(Task::perform(
                    art::load(self.http.clone(), key),
                    move |art| Message::Artwork(done.clone(), art),
                ));
            }
        }
        Task::batch(tasks)
    }

    fn covers(&mut self, tracks: &[Track]) -> Task<Message> {
        // Long lists load theirs while scrolling.
        let urls: Vec<_> = tracks
            .iter()
            .take(80)
            .map(|track| track.artwork().map(str::to_owned))
            .collect();
        self.artwork(urls, art::Size::Small)
    }

    // Playing

    fn play(&mut self, list: &List, index: usize) -> Task<Message> {
        let tracks = self.list(list).to_vec();
        if tracks.get(index).is_none_or(Track::is_blocked) {
            self.say("SoundCloud doesn't let other apps play this track");
            return Task::none();
        }
        self.shuffle_round += 1;
        self.player.queue.set(&tracks, index);
        self.playing_from = Some(list.clone());
        self.failures = 0;
        let start = self.start(None);
        Task::batch([start, self.shuffle_all()])
    }

    fn shuffle_from(&mut self, list: &List, urn: &str) -> Task<Message> {
        let at = self.list(list).iter().position(|track| track.urn == urn);
        self.player.queue.shuffle = true;
        at.map_or(Task::none(), |at| self.play(list, at))
    }

    fn start(&mut self, fade: Option<f64>) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        if let Some(art) = self
            .current_art()
            .cloned()
            .or_else(|| self.previous_art.clone())
        {
            self.previous_art = Some(art);
        }
        self.art_fade = fade_in();
        self.scroll = 0.0;
        self.dragging = None;
        if self.settings.scene_per_song {
            // Never asks for a task of its own.
            drop(self.update(Message::Scene(self.settings.scene.step(1))));
        }
        if let Some(media) = &mut self.media {
            media.show(&track);
        }
        let mut tasks = vec![
            self.artwork([track.artwork().map(str::to_owned)], art::Size::Large),
            self.fetch_lyrics(&track),
            self.queue_covers(),
        ];
        tasks.push(match self.player.start(fade) {
            Some(load) => run(load),
            None => {
                let open = match &self.page {
                    Page::Song(urn) => Some(urn.as_str()),
                    _ => None,
                };
                self.player.stop_downloads(open);
                let fetch = self.fetch(track);
                Task::batch([fetch, self.player.stream().map_or(Task::none(), run)])
            }
        });
        Task::batch(tasks)
    }

    fn fetch(&mut self, track: Track) -> Task<Message> {
        let Some(stream) = self.player.claim(&track) else {
            return Task::none();
        };
        let urn = track.urn.clone();
        Task::perform(self.backend.clone().audio(track, stream), move |result| {
            Message::Fetched(urn.clone(), result)
        })
    }

    fn fetch_lyrics(&mut self, track: &Track) -> Task<Message> {
        if !self.settings.lyrics {
            self.lyrics = Lyrics::Off;
            return Task::none();
        }
        if matches!(self.backend, Backend::Demo) {
            self.lyrics = Lyrics::Synced(demo::lyrics());
            return Task::none();
        }
        self.lyrics = Lyrics::Loading;
        let urn = track.urn.clone();
        Task::perform(
            lyrics::fetch(self.http.clone(), track.clone()),
            move |lyrics| Message::LyricsReady(urn.clone(), lyrics),
        )
    }

    fn look_ahead(&mut self) -> Task<Message> {
        let wanted = self.player.wanted();
        Task::batch(wanted.into_iter().map(|track| self.fetch(track)))
    }

    /// Gets the next track into memory early, or finds more music when the queue runs out.
    fn prepare_next(&mut self) -> Task<Message> {
        // The list goes on after the songs loaded so far.
        let ends = self.player.queue.upcoming().next().is_none();
        let goes_on = self.playing_from == Some(List::Likes) && self.likes_next.is_some();
        let more = (ends && goes_on).then(|| self.update(Message::MoreLikes));
        self.player.trim();
        if self.player.queue.peek().is_some() {
            let next = self.look_ahead();
            return Task::batch([next, more.unwrap_or_else(Task::none)]);
        }
        if let Some(more) = more {
            return more;
        }
        let Some(track) = self
            .player
            .queue
            .current()
            .filter(|track| !track.is_local())
        else {
            return Task::none();
        };
        if !self.settings.autoplay {
            return Task::none();
        }
        let generation = self.player.generation;
        Task::perform(
            self.backend.clone().related(track.urn.clone()),
            move |result| Message::Autoplay(generation, result),
        )
    }

    fn advance(&mut self, skip: bool, fade: Option<f64>) -> Task<Message> {
        if self.player.queue.advance(skip) {
            return self.start(fade);
        }
        if !skip {
            self.player.stop();
        }
        Task::none()
    }

    fn playback_failed(&mut self, reason: String) -> Task<Message> {
        self.failures += 1;
        let title = self
            .player
            .queue
            .current()
            .map_or("The track", |track| &track.title);
        self.say(format!("{title}: {reason}"));
        if self.failures < MAX_FAILURES && self.player.queue.advance(true) {
            return self.start(None);
        }
        self.player.stop();
        Task::none()
    }

    pub fn seek(&mut self, position: f64) {
        if matches!(self.player.phase, Phase::Playing | Phase::Paused) {
            let position = position.clamp(0.0, (self.player.duration - 0.5).max(0.0));
            if self.player.engine.seek(position).is_err() {
                self.say("Can't jump to that point in this track");
            }
            if let Some(media) = &mut self.media {
                media.moved();
            }
        } else {
            self.player.resume_at(position);
        }
    }

    fn tick(&mut self) -> Task<Message> {
        self.now = Instant::now();
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() > Duration::from_secs(5))
        {
            self.toast = None;
        }
        self.player.watch_spectrum(self.open.value());
        self.keep_place();
        let mut tasks = Vec::new();
        for command in self
            .media
            .as_ref()
            .map(MediaKeys::commands)
            .unwrap_or_default()
        {
            let playing = self.player.phase == Phase::Playing;
            tasks.push(match command {
                Command::Play if playing => Task::none(),
                Command::Pause if !playing => Task::none(),
                Command::Play | Command::Pause | Command::Toggle => self.update(Message::Toggle),
                Command::Next => self.update(Message::Next),
                Command::Previous => self.update(Message::Previous),
                Command::SeekTo(at) => self.update(Message::SeekTo(at)),
                Command::SeekBy(by) => self.update(Message::SeekTo(self.player.position() + by)),
            });
        }
        for signal in self.player.signals() {
            tasks.push(match signal {
                Signal::Ended => self.advance(false, None),
                Signal::Failed(reason) => {
                    tracing::warn!("audio engine: {reason}");
                    Task::none()
                }
            });
        }
        if self.sync_due.is_some_and(|due| due <= self.now) {
            tasks.push(self.update(Message::SyncCheck));
        }
        if self.player.is_slow() {
            tasks.push(self.look_ahead());
        }
        if let Some(fade) = self.player.due(self.settings.crossfade) {
            tasks.push(self.advance(false, Some(fade)));
        }
        if let Some(media) = &mut self.media {
            media.sync(&self.player);
        }
        Task::batch(tasks)
    }

    fn keep_sync(&mut self, sync: Waiting) {
        let again = Instant::now() + Duration::from_secs(30);
        self.sync_due = (sync.waiting() > 0).then_some(again);
        self.sync = Some(sync);
    }

    fn frame(&mut self, now: Instant) -> Task<Message> {
        let elapsed = now
            .saturating_duration_since(self.now)
            .as_secs_f32()
            .min(0.1);
        self.now = now;
        self.player.animate();
        let pace = match self.player.phase {
            Phase::Playing => 0.7 + self.player.bass() * 1.8,
            _ => 0.2,
        };
        self.flow.go_on(elapsed * pace);
        if let Lyrics::Synced(lines) = &self.lyrics {
            let target = crate::views::now_playing::lyric_offset(self, lines);
            self.scroll += (target - self.scroll) * (1.0 - (-elapsed * 6.0).exp());
        }
        let pull = crate::views::queue::pull(self) * elapsed;
        if pull != 0.0 {
            return operation::scroll_by(
                crate::views::queue::id(self.open.value()),
                AbsoluteOffset { x: 0.0, y: pull },
            );
        }
        let Some((shelf, left)) = self.glide else {
            return Task::none();
        };
        let step = left * (1.0 - (-elapsed * 11.0).exp());
        self.glide = (left.abs() > 1.0).then_some((shelf, left - step));
        operation::scroll_by(
            Id::from(crate::views::shelf_id(shelf)),
            AbsoluteOffset { x: step, y: 0.0 },
        )
    }

    /// Works out the waveform of a song from its audio, away from the interface.
    fn measure(&self, urn: &str, audio: &Audio) -> Task<Message> {
        if self.peaks.iter().any(|(of, _)| of == urn) {
            return Task::none();
        }
        let (urn, audio) = (urn.to_owned(), audio.clone());
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || sc_audio::envelope(&audio, PEAKS))
                    .await
                    .ok()
                    .flatten()
                    .map(Peaks::from)
            },
            move |peaks| Message::Peaks(urn.clone(), peaks),
        )
    }

    /// SoundCloud Desktop's servers only know what they delivered, so the app remembers itself.
    /// Shows the last song where it was left, ready to go on.
    pub fn restore(&mut self, session: store::Session, place: &store::Place) -> Task<Message> {
        let songs: Vec<Track> = session.songs.into_iter().map(Track::from).collect();
        // A file may be gone by now.
        let there = |track: &Track| track.local.as_ref().is_none_or(|file| file.exists());
        if !songs.get(session.at).is_some_and(there) {
            return Task::none();
        }
        let queue = &mut self.player.queue;
        queue.restore(songs, session.at, session.shuffle, session.repeat);
        let Some(track) = queue.current().cloned() else {
            return Task::none();
        };
        let known = place.urn == track.urn;
        self.player
            .resume_at(if known { place.seconds } else { 0.0 });
        let art = track.artwork().map(str::to_owned);
        Task::batch([
            self.artwork([art.clone()], art::Size::Large),
            self.artwork([art], art::Size::Small),
            self.warm_up(),
        ])
    }

    /// Loads the restored song, so it plays at once and shows its waveform.
    fn warm_up(&mut self) -> Task<Message> {
        let track = self.player.queue.current().cloned();
        let track = track.filter(|track| {
            self.player.phase == Phase::Idle
                && self.player.is_shown()
                && (track.is_local() || self.user().is_some())
        });
        track.map_or(Task::none(), |track| self.fetch(track))
    }

    /// Notes about once a second what plays and where, as the app may be quit at any time.
    fn keep_place(&mut self) {
        const BEFORE: usize = 30;
        const AFTER: usize = 400;
        if self.kept.at.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.kept.at = Instant::now();
        let queue = &self.player.queue;
        let Some(track) = queue.current() else { return };
        if matches!(self.backend, Backend::Demo) || (self.user().is_none() && !track.is_local()) {
            return;
        }
        let (songs, at) = queue.around(BEFORE, AFTER);
        let mut hasher = std::hash::DefaultHasher::new();
        songs.iter().for_each(|track| track.urn.hash(&mut hasher));
        (at, queue.shuffle, queue.repeat).hash(&mut hasher);
        let queue_now = hasher.finish();
        if queue_now != self.kept.queue {
            self.kept.queue = queue_now;
            let session = store::Session {
                songs: songs.into_iter().map(store::Kept::from).collect(),
                at,
                shuffle: queue.shuffle,
                repeat: queue.repeat,
            };
            session.save();
        }
        let seconds = self.player.position();
        if self.kept.urn != track.urn || (self.kept.seconds - seconds).abs() > 0.3 {
            self.kept.urn = track.urn.clone();
            self.kept.seconds = seconds;
            let urn = track.urn.clone();
            store::Place { urn, seconds }.save();
        }
    }

    fn remember(&mut self) {
        let Some(track) = self.player.queue.current().cloned() else {
            return;
        };
        if !matches!(self.backend, Backend::Relay(_)) || track.is_local() {
            return;
        }
        let mut history = match std::mem::take(&mut self.recent) {
            Remote::Ready(history) => history,
            _ => store::history(),
        };
        history.retain(|other| other.urn != track.urn);
        history.insert(0, track);
        history.truncate(KEPT_HISTORY);
        store::save_history(&history);
        self.recent = Remote::Ready(history);
    }

    // Account

    fn connect(&mut self) -> Task<Message> {
        let credentials = Credentials {
            client_id: self.credentials.client_id.trim().into(),
            client_secret: self.credentials.client_secret.trim().into(),
        };
        if credentials.client_id.is_empty() || credentials.client_secret.is_empty() {
            self.say("Enter your client ID and client secret first");
            return Task::none();
        }
        self.secrets = Secrets {
            credentials: Some(credentials.clone()),
            ..Secrets::default()
        };
        if let Err(error) = self.secrets.save() {
            tracing::warn!("keychain: {error}");
            self.say("The keychain isn't available, so you'll have to sign in again next time");
        }
        let client = client(credentials, &self.secrets);
        self.backend = Backend::SoundCloud(client.clone());
        self.session = Session::Connecting;
        let (task, handle) =
            Task::perform(async move { client.sign_in().await }, Message::Connected).abortable();
        self.connecting = Some(handle);
        task
    }

    /// Signs in through SoundCloud Desktop's servers.
    fn sign_in(&mut self) -> Task<Message> {
        let relay = relay(None);
        self.backend = Backend::Relay(relay.clone());
        self.session = Session::Connecting;
        let (task, handle) =
            Task::perform(async move { relay.sign_in().await }, Message::Connected).abortable();
        self.connecting = Some(handle);
        task
    }

    fn signed_out(&mut self) {
        self.session = Session::SignedOut;
        self.backend = Backend::None;
        self.likes = Remote::Idle;
        self.likes_next = None;
        self.loading_likes = false;
        self.all_likes = false;
        self.playing_from = None;
        self.liked.clear();
        self.sync = None;
        self.sync_due = None;
        self.syncing = Syncing::Idle;
        self.found = Remote::Idle;
        self.known.clear();
        self.songs.clear();
        self.playlists = Remote::Idle;
        self.playlist_tracks.clear();
        self.recent = Remote::Idle;
        self.mine = Remote::Idle;
        self.results = Remote::Idle;
        self.shelves.clear();
    }

    /// Shows an error, and asks for a new sign-in when that is what is wrong.
    fn failed(&mut self, error: &Error) {
        if *error == Error::SignedOut && self.user().is_some() {
            self.signed_out();
            self.say("Your SoundCloud sign-in has expired. Please connect again");
        } else {
            self.say(error.to_string());
        }
    }

    /// The server sends a change on within seconds, if all goes well.
    fn sync_soon(&mut self) {
        self.sync_due = Some(Instant::now() + Duration::from_secs(7));
    }

    fn mark_liked(&mut self, tracks: &[Track]) {
        self.liked
            .extend(tracks.iter().map(|track| track.urn.clone()));
    }

    fn set_liked(&mut self, track: &Track, liked: bool) {
        if liked {
            self.liked.insert(track.urn.clone());
        } else {
            self.liked.remove(&track.urn);
        }
        if let Remote::Ready(likes) = &mut self.likes {
            likes.retain(|other| other.urn != track.urn);
            if liked {
                likes.insert(0, track.clone());
            }
        }
    }

    /// Whether the open page has a search field of its own.
    fn has_filter(&self) -> bool {
        match &self.page {
            Page::Likes => self.likes.ready().is_some_and(|songs| !songs.is_empty()),
            Page::Library | Page::Recent | Page::Playlists | Page::Playlist(_) => true,
            Page::Profile => self.mine.ready().is_some_and(|songs| !songs.is_empty()),
            Page::Downloads => !self.downloads.is_empty(),
            _ => false,
        }
    }

    fn key(&mut self, key: Key, modifiers: keyboard::Modifiers) -> Task<Message> {
        let letter = match &key {
            Key::Character(letter) => letter.to_lowercase(),
            _ => String::new(),
        };
        if modifiers.command() {
            return match (letter.as_str(), &key) {
                ("f", _) if self.has_filter() && !self.open.value() => {
                    operation::focus(Id::new(FILTER))
                }
                ("k" | "f", _) => {
                    let task = if self.open.value() {
                        self.arrive()
                    } else {
                        Task::none()
                    };
                    task.chain(operation::focus(Id::new(SEARCH)))
                }
                ("[", _) => self.update(Message::Back),
                ("]", _) => self.update(Message::Forward),
                (",", _) => self.go(Page::Settings),
                ("w", _) if cfg!(target_os = "macos") => self.update(Message::HideApp),
                ("l", _) => self.update(Message::ToggleNowPlaying),
                (_, Key::Named(Named::ArrowRight)) => self.update(Message::Next),
                (_, Key::Named(Named::ArrowLeft)) => self.update(Message::Previous),
                _ => Task::none(),
            };
        }
        match key {
            Key::Named(Named::Escape) if self.dragged.is_some() => self.dragged = None,
            Key::Named(Named::Escape) if self.popup.is_some() => self.popup = None,
            Key::Named(Named::Escape) if self.scene_menu => self.scene_menu = false,
            Key::Character(letter) if letter == "b" && self.open.value() => {
                return self.update(Message::Scene(self.settings.scene.step(1)));
            }
            Key::Named(Named::Escape) if self.open.value() => {
                self.open.go_mut(false, Instant::now())
            }
            Key::Named(Named::Escape) if !self.filter.is_empty() => {
                return self.update(Message::Filter(String::new()));
            }
            Key::Character(letter) if letter == "m" => return self.update(Message::Mute),
            Key::Named(Named::Space) => return self.update(Message::Toggle),
            Key::Named(Named::ArrowRight) => self.seek(self.player.position() + 5.0),
            Key::Named(Named::ArrowLeft) => self.seek(self.player.position() - 5.0),
            _ => {}
        }
        Task::none()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => return self.tick(),
            Message::Frame(now) => return self.frame(now),
            Message::Quiet => {}
            Message::Opened(id) => {
                self.window = Some(id);
                native::hide_buttons();
                let mut tasks = Vec::new();
                #[cfg(target_os = "windows")]
                tasks.push(window::run(id, |window| {
                    use iced::window::raw_window_handle::RawWindowHandle;
                    match window.window_handle().map(|handle| handle.as_raw()) {
                        Ok(RawWindowHandle::Win32(handle)) => {
                            Message::NativeWindow(handle.hwnd.get() as usize)
                        }
                        _ => Message::Quiet,
                    }
                }));
                #[cfg(not(target_os = "windows"))]
                if self.tour.is_none() {
                    self.media = MediaKeys::new(None);
                }
                if self.tour.is_some() {
                    tasks.push(crate::tour::begin());
                }
                return Task::batch(tasks);
            }
            #[cfg(target_os = "windows")]
            Message::NativeWindow(handle) => self.media = MediaKeys::new(Some(handle)),
            Message::Resized(size) => self.size = size,
            // Coming back from editing the profile on soundcloud.com shows the new one.
            Message::Focused => {
                if self.page == Page::Profile && self.user().is_some() {
                    return Task::perform(self.backend.clone().me(), Message::Me);
                }
            }
            Message::DragWindow => return self.window.map_or(Task::none(), window::drag),
            Message::ZoomWindow => {
                return self.window.map_or(Task::none(), window::toggle_maximize);
            }
            Message::Key(key, modifiers) => return self.key(key, modifiers),

            Message::Go(page) => return self.go(page),
            Message::Back => {
                if self.open.value() {
                    self.open.go_mut(false, Instant::now());
                } else if let Some(page) = self.back.pop() {
                    let old = std::mem::replace(&mut self.page, page);
                    let task = self.turn();
                    self.forward.push(old);
                    return task;
                }
            }
            Message::Forward => {
                if let Some(page) = self.forward.pop() {
                    let old = std::mem::replace(&mut self.page, page);
                    let task = self.turn();
                    self.back.push(old);
                    return task;
                }
            }
            Message::ToggleNowPlaying => {
                if self.player.queue.current().is_some() || self.open.value() {
                    let open = !self.open.value();
                    if open {
                        self.panel = None;
                    }
                    self.popup = None;
                    self.scene_menu = false;
                    self.now = Instant::now();
                    self.open.go_mut(open, self.now);
                }
            }
            Message::ShowPanel(panel) => {
                self.panel = if self.panel == Some(panel) && self.open.value() {
                    None
                } else {
                    Some(panel)
                };
                self.queue_offsets[1] = 0.0;
                if !self.open.value() {
                    let open = self.update(Message::ToggleNowPlaying);
                    self.panel = Some(panel);
                    return Task::batch([self.queue_covers(), open]);
                }
                return self.queue_covers();
            }
            Message::Popup(popup) => {
                self.playlist_name.clear();
                self.popup = Some(popup);
                self.menu_at = self.pressed;
                self.menu_playlists = false;
                self.now = Instant::now();
                self.pop = motion(false, 260).go(true, self.now);
                if self.user().is_some() && self.playlists.needs_load() {
                    return self.load_playlists();
                }
            }
            Message::ClosePopup => self.popup = None,
            Message::Pressed(at) => self.pressed = at,
            Message::ToggleQueue => {
                self.now = Instant::now();
                let open = !self.queue_side.value();
                self.queue_side.go_mut(open, self.now);
                self.queue_offsets[0] = 0.0;
                let top = operation::scroll_to(
                    crate::views::queue::id(false),
                    AbsoluteOffset { x: 0.0, y: 0.0 },
                );
                return Task::batch([top, self.queue_covers()]);
            }
            Message::QueueScrolled(big, offset) => {
                self.queue_offsets[usize::from(big)] = offset;
                return self.queue_covers();
            }
            Message::Unqueue(place) => {
                self.player.queue.remove(place);
                return Task::batch([self.prepare_next(), self.queue_covers()]);
            }
            Message::Drag(track, from, at) => {
                self.popup = None;
                self.dragged = Some(Dragged { track, from, at });
            }
            Message::DragMoved(at) => {
                if let Some(dragged) = &mut self.dragged {
                    dragged.at = at;
                }
            }
            Message::Peek(peek) => self.peek = peek,
            Message::Dropped => {
                let target = crate::views::queue::target(self);
                let (Some(dragged), Some(before)) = (self.dragged.take(), target) else {
                    return Task::none();
                };
                let Dragged { track, from, .. } = dragged;
                if track.is_blocked() {
                    self.say("This song only plays on SoundCloud".to_owned());
                    return Task::none();
                }
                if self.player.queue.is_empty() {
                    return self.update(Message::PlayNext(track));
                }
                match from {
                    Some(place) => self.player.queue.shift(place, &track.urn, before),
                    None => self.player.queue.insert(before, track),
                }
                return Task::batch([self.prepare_next(), self.queue_covers()]);
            }
            Message::MenuPlaylists(shown) => self.menu_playlists = shown,

            Message::ToggleSidebar => {
                self.settings.sidebar = !self.settings.sidebar;
                self.now = Instant::now();
                self.side.go_mut(self.settings.sidebar, self.now);
                self.save();
            }
            Message::Scene(scene) if scene != self.settings.scene => {
                self.scene_from = std::mem::replace(&mut self.settings.scene, scene);
                self.scene_fade = motion(false, 900).go(true, Instant::now());
                self.save();
            }
            Message::Scene(_) => {}
            Message::ScenePerSong(on) => {
                self.settings.scene_per_song = on;
                self.save();
            }
            Message::Backdrop(backdrop) => {
                self.settings.backdrop = backdrop;
                self.save();
            }
            Message::Palette(palette) => {
                self.settings.palette = palette;
                self.save();
            }
            Message::Accent(accent) => {
                self.settings.accent = accent;
                self.save();
            }
            Message::HideApp => native::hide_app(),
            Message::Minimize => {
                return self
                    .window
                    .map_or(Task::none(), |id| window::minimize(id, true));
            }
            Message::FullScreen => native::full_screen(),
            Message::ToggleScenes => self.scene_menu = !self.scene_menu,
            Message::Slide(shelf, direction) => {
                let left = match self.glide {
                    Some((moving, left)) if moving == shelf => left,
                    _ => 0.0,
                };
                self.now = Instant::now();
                self.glide = Some((shelf, left + direction * 546.0));
            }

            Message::SignIn => return self.sign_in(),
            Message::KeyForm => self.key_form = true,
            Message::ClientId(text) => self.credentials.client_id = text,
            Message::ClientSecret(text) => self.credentials.client_secret = text,
            Message::Connect => return self.connect(),
            Message::Connected(Ok(user)) => {
                let avatar = user.avatar_url.clone();
                self.session = Session::SignedIn(user);
                self.sync_due = Some(Instant::now());
                return Task::batch([
                    self.warm_up(),
                    self.load_likes(),
                    self.load_playlists(),
                    self.artwork([avatar], art::Size::Large),
                    self.arrive(),
                ]);
            }
            Message::Connected(Err(error @ (Error::Network(_) | Error::RateLimited(_)))) => {
                self.session = Session::Unreachable(error.to_string());
            }
            Message::Connected(Err(error)) => {
                self.session = Session::SignedOut;
                self.say(error.to_string());
            }
            Message::CancelConnect => {
                if let Some(connecting) = self.connecting.take() {
                    connecting.abort();
                }
                self.session = Session::SignedOut;
            }
            Message::Reconnect => {
                self.session = Session::Connecting;
                let (task, handle) =
                    Task::perform(self.backend.clone().me(), Message::Connected).abortable();
                self.connecting = Some(handle);
                return task;
            }
            Message::Me(Ok(user)) => {
                let avatar = user.avatar_url.clone();
                self.session = Session::SignedIn(user);
                return self.artwork([avatar], art::Size::Large);
            }
            Message::Me(Err(error)) => self.failed(&error),
            Message::Disconnect => {
                let backend = self.backend.clone();
                self.signed_out();
                self.player.stop();
                return Task::perform(
                    async move {
                        match backend {
                            Backend::SoundCloud(client) => client.disconnect().await,
                            Backend::Relay(relay) => relay.disconnect().await,
                            Backend::Demo | Backend::None => return,
                        }
                        Secrets::clear();
                        store::clear_history();
                        store::clear_session();
                    },
                    |()| Message::Disconnected,
                );
            }
            Message::Disconnected => {
                self.credentials = Credentials::default();
                self.say("Disconnected from SoundCloud");
            }

            Message::Likes(result) => {
                let refreshing = result.as_ref().is_ok_and(|page| page.refreshing);
                let again = self.look_again(refreshing);
                let next = result.as_ref().ok().and_then(|page| page.next_href.clone());
                self.likes = result.map(|page| page.collection).into();
                self.likes_next = next;
                let tracks = self.list(&List::Likes).to_vec();
                self.mark_liked(&tracks);
                let covers = Task::batch([self.covers(&tracks), again]);
                return match self.shelves.is_empty() {
                    true => Task::batch([covers, self.load_shelves()]),
                    false => covers,
                };
            }
            Message::ScrollTo(offset) => {
                let reach = Reach {
                    offset,
                    ..self.reach
                };
                let to = AbsoluteOffset {
                    x: None,
                    y: Some(offset),
                };
                return Task::batch([
                    operation::scroll_to(Id::new(crate::views::PAGE), to),
                    self.update(Message::Scrolled(reach)),
                ]);
            }
            Message::Scrolled(reach) => {
                let count = usize::MAX / 2;
                let before = self.rows_near(count);
                self.reach = reach;
                if self.rows_near(count) != before {
                    return self.covers_near();
                }
            }
            Message::LikesAgain => {
                return Task::perform(self.backend.clone().likes(), Message::LikesSeen);
            }
            Message::LikesSeen(result) => {
                let Ok(page) = result else {
                    return Task::none();
                };
                let same = |(new, old): (&Track, &Track)| new.urn == old.urn;
                let known = self.list(&List::Likes);
                if known.len() < page.collection.len()
                    || !page.collection.iter().zip(known).all(same)
                {
                    return self.update(Message::Likes(Ok(page)));
                }
                return self.look_again(page.refreshing);
            }
            Message::SyncCheck => {
                self.sync_due = None;
                return Task::perform(self.backend.clone().sync(), Message::Synced);
            }
            Message::Synced(Ok(sync)) => {
                tracing::info!("changes on their way to SoundCloud: {sync:?}");
                let trouble = |sync: &Waiting| sync.needs_relogin || sync.stuck() > 0;
                if trouble(&sync) && !self.sync.as_ref().is_some_and(trouble) {
                    self.say("Some changes haven't reached SoundCloud. Settings shows more");
                }
                // What a click has shown holds until something changes.
                match self.syncing {
                    Syncing::Done if sync.waiting() > 0 => self.syncing = Syncing::Idle,
                    Syncing::Late if sync.waiting() == 0 => self.syncing = Syncing::Done,
                    _ => {}
                }
                self.keep_sync(sync);
            }
            Message::Synced(Err(error)) => {
                tracing::warn!("sync: {error}");
                self.sync_due = Some(Instant::now() + Duration::from_secs(60));
            }
            Message::SyncNow => {
                if !matches!(self.syncing, Syncing::Busy(_)) {
                    self.syncing = Syncing::Busy(Instant::now());
                    self.sync_due = None;
                    return Task::perform(self.backend.clone().sync_now(), Message::SyncTried);
                }
            }
            Message::SyncTried(result) => match result {
                Ok(sync) => {
                    self.syncing = match sync.waiting() {
                        0 => Syncing::Done,
                        _ => Syncing::Late,
                    };
                    self.keep_sync(sync);
                }
                Err(error) => {
                    self.syncing = Syncing::Failed(error.to_string());
                    self.sync_due = Some(Instant::now() + Duration::from_secs(60));
                }
            },
            Message::Reload => {
                if self.user().is_none() {
                    return self.scan();
                }
                self.sync_due = Some(Instant::now());
                self.playlist_tracks.clear();
                let mut tasks = vec![self.load_likes(), self.load_playlists()];
                if !matches!(self.page, Page::Likes | Page::Library | Page::Playlists) {
                    tasks.push(self.update(Message::Refresh));
                }
                if matches!(self.page, Page::Library) {
                    tasks.push(self.load_recent());
                }
                return Task::batch(tasks);
            }
            Message::Find(find) => {
                self.find = find;
                return Task::batch([self.scroll_up(), self.find_playlists()]);
            }
            Message::Found(round, result) => {
                if round == self.search_round {
                    let found = result.as_deref().unwrap_or_default();
                    let urls: Vec<_> = found.iter().map(|one| one.artwork_url.clone()).collect();
                    for playlist in found {
                        self.known.insert(playlist.urn.clone(), playlist.clone());
                    }
                    self.found = result.into();
                    return self.artwork(urls, art::Size::Small);
                }
            }
            Message::OpenSong(track) => {
                let urn = track.urn.clone();
                self.songs.entry(urn.clone()).or_insert_with(|| Song {
                    list: vec![track],
                    details: Remote::Idle,
                    comments: Remote::Idle,
                    comments_next: None,
                    unfolded: false,
                });
                return self.go(Page::Song(urn));
            }
            Message::SongInfo(urn, result) => {
                if let Some(song) = self.songs.get_mut(&urn) {
                    song.details = match result {
                        Ok((track, details)) => {
                            // The link and numbers in lists can be missing or old.
                            if track.urn == urn {
                                song.list[0] = track;
                            }
                            Remote::Ready(details)
                        }
                        Err(error) => {
                            tracing::warn!("song: {error}");
                            Remote::Failed(error.to_string())
                        }
                    };
                    let track = song.list[0].clone();
                    return self.shape(track);
                }
            }
            Message::SongSimilar(urn, result) => {
                let mut similar = result.unwrap_or_default();
                similar.retain(|track| track.urn != urn);
                if let Some(song) = self.songs.get_mut(&urn) {
                    song.list.truncate(1);
                    song.list.extend(similar.iter().cloned());
                }
                return self.covers(&similar);
            }
            Message::Comments(urn, result) => {
                let Some(song) = self.songs.get_mut(&urn) else {
                    return Task::none();
                };
                match result {
                    Ok(page) => {
                        tracing::info!(
                            "{} comments, more: {}",
                            page.collection.len(),
                            page.next_href.is_some()
                        );
                        song.comments = Remote::Ready(page.collection.clone());
                        song.comments_next = page.next_href;
                        return self.faces(&page.collection);
                    }
                    Err(error) => song.comments = Remote::Failed(error.to_string()),
                }
            }
            Message::MoreComments => {
                if let Page::Song(urn) = &self.page
                    && !self.loading_comments
                    && let Some(next) = self
                        .songs
                        .get(urn)
                        .and_then(|song| song.comments_next.clone())
                {
                    let urn = urn.clone();
                    self.loading_comments = true;
                    self.more_failed = false;
                    return Task::perform(
                        self.backend.clone().more_comments(next),
                        move |result| Message::CommentsMore(urn.clone(), result),
                    );
                }
            }
            Message::CommentsMore(urn, result) => {
                self.loading_comments = false;
                match result {
                    Ok(page) => {
                        if let Some(song) = self.songs.get_mut(&urn)
                            && let Remote::Ready(comments) = &mut song.comments
                        {
                            // New comments shift the pages, which repeats some.
                            let known: HashSet<_> =
                                comments.iter().map(|comment| comment.urn.clone()).collect();
                            let new = page.collection.iter();
                            comments.extend(new.filter(|one| !known.contains(&one.urn)).cloned());
                            song.comments_next = page.next_href;
                        }
                        return self.faces(&page.collection);
                    }
                    Err(error) => {
                        self.more_failed = true;
                        self.failed(&error);
                    }
                }
            }
            Message::UnfoldAbout => {
                if let Page::Song(urn) = &self.page
                    && let Some(song) = self.songs.get_mut(urn)
                {
                    song.unfolded = !song.unfolded;
                }
            }
            Message::JumpTo(seconds) => self.seek(seconds),
            Message::MoreLikes => {
                if let Some(next) = self.likes_next.clone().filter(|_| !self.loading_likes) {
                    self.loading_likes = true;
                    self.more_failed = false;
                    return Task::perform(self.backend.clone().more(next), Message::LikesMore);
                }
            }
            Message::LikesMore(result) => {
                self.loading_likes = false;
                let page = match result {
                    Ok(page) => page,
                    Err(error) => {
                        self.all_likes = false;
                        self.more_failed = true;
                        self.failed(&error);
                        return Task::none();
                    }
                };
                self.likes_next = page.next_href;
                self.mark_liked(&page.collection);
                if let Remote::Ready(likes) = &mut self.likes {
                    // Liking a song meanwhile shifts the pages, which repeats some.
                    let known: HashSet<_> = likes.iter().map(|track| track.urn.clone()).collect();
                    let new = page.collection.iter();
                    likes.extend(new.filter(|track| !known.contains(&track.urn)).cloned());
                }
                let mut tasks = vec![self.covers_near()];
                if self.playing_from == Some(List::Likes) {
                    let ended = self.player.queue.upcoming().next().is_none();
                    self.player.queue.join(&page.collection);
                    if ended {
                        tasks.push(self.prepare_next());
                    }
                }
                self.all_likes &= self.likes_next.is_some();
                if self.all_likes {
                    tasks.push(self.update(Message::MoreLikes));
                }
                return Task::batch(tasks);
            }
            Message::Playlists(result) => {
                self.playlists = result.into();
                let urls: Vec<_> = self
                    .playlists
                    .ready()
                    .into_iter()
                    .flatten()
                    .map(|playlist| playlist.artwork_url.clone())
                    .collect();
                return self.artwork(urls, art::Size::Small);
            }
            Message::PlaylistTracks(urn, result) => {
                let task = self.covers(result.as_deref().unwrap_or_default());
                self.playlist_tracks.insert(urn, result.into());
                return task;
            }
            Message::Recent(result) => {
                let task = self.covers(result.as_deref().unwrap_or_default());
                self.recent = result.into();
                return task;
            }
            Message::Mine(result) => {
                let task = self.covers(result.as_deref().unwrap_or_default());
                self.mine = result.into();
                return task;
            }
            Message::ShelfTracks(round, index, result) => {
                if round == self.shelf_round && index < self.shelves.len() {
                    let task = self.covers(result.as_deref().unwrap_or_default());
                    self.shelves[index].tracks = result.into();
                    return task;
                }
            }
            Message::Query(text) => self.query = text,
            Message::Search => {
                let query = self.query.trim().to_owned();
                if query.is_empty() {
                    return Task::none();
                }
                if self.user().is_none() {
                    self.say("Connect SoundCloud to search");
                    return self.go(Page::Discover);
                }
                self.search_round += 1;
                let round = self.search_round;
                self.searched = query.clone();
                self.results = Remote::Loading;
                self.results_next = None;
                self.loading_more = false;
                self.found = Remote::Idle;
                if query.starts_with("https://") {
                    self.find = Find::Songs;
                }
                let playlists = self.find_playlists();
                let top = self.scroll_up();
                let search = Task::perform(self.backend.clone().search(query), move |result| {
                    Message::Results(round, result)
                });
                return Task::batch([top, self.go(Page::Search), search, playlists]);
            }
            Message::Results(round, result) => {
                if round == self.search_round {
                    self.results_next =
                        result.as_ref().ok().and_then(|page| page.next_href.clone());
                    self.results = result.map(|page| page.collection).into();
                    let tracks = self.list(&List::Results).to_vec();
                    return self.covers(&tracks);
                }
            }
            Message::MoreResults => {
                if let Some(next) = self.results_next.clone().filter(|_| !self.loading_more) {
                    self.loading_more = true;
                    self.more_failed = false;
                    let round = self.search_round;
                    return Task::perform(self.backend.clone().more(next), move |result| {
                        Message::ResultsMore(round, result)
                    });
                }
            }
            Message::ResultsMore(round, result) => {
                if round != self.search_round {
                    return Task::none();
                }
                self.loading_more = false;
                match result {
                    Ok(page) => {
                        self.results_next = page.next_href;
                        if let Remote::Ready(results) = &mut self.results {
                            results.extend(page.collection);
                        }
                        return self.covers_near();
                    }
                    Err(error) => {
                        self.more_failed = true;
                        self.failed(&error);
                    }
                }
            }

            Message::Refresh => {
                if self.user().is_none() {
                    return self.scan();
                }
                return match self.page.clone() {
                    Page::Discover => self.load_shelves(),
                    Page::Search => self.update(Message::Search),
                    Page::Likes => self.load_likes(),
                    Page::Playlists => self.load_playlists(),
                    Page::Recent => self.load_recent(),
                    Page::Downloads => self.scan(),
                    Page::Library => {
                        Task::batch([self.load_likes(), self.load_playlists(), self.load_recent()])
                    }
                    Page::Playlist(urn) => self.load_playlist(urn),
                    Page::Song(urn) => self.load_song(urn),
                    Page::Profile | Page::Settings => {
                        Task::perform(self.backend.clone().me(), Message::Me)
                    }
                };
            }

            Message::Play(list, index) => {
                let urn = self.list(&list).get(index).map(|track| track.urn.clone());
                if self.player.phase != Phase::Idle
                    && urn.is_some_and(|urn| self.player.is_current(&urn))
                {
                    return self.update(Message::Toggle);
                }
                return self.play(&list, index);
            }
            Message::PlayAll(list, shuffle) => {
                self.popup = None;
                self.shuffle_round += 1;
                let tracks = self.list(&list);
                let mut playable: Vec<usize> = (0..tracks.len())
                    .filter(|&at| !tracks[at].is_blocked())
                    .collect();
                if playable.is_empty() {
                    self.say("There is nothing to play here yet");
                    return Task::none();
                }
                if !shuffle {
                    self.player.queue.shuffle = false;
                    return self.play(&list, playable[0]);
                }
                // Any song may come first, so it is one that doesn't have to be waited for.
                let (some, _) =
                    rand::seq::SliceRandom::partial_shuffle(&mut playable[..], &mut rand::rng(), 5);
                let urns: Vec<_> = some.iter().map(|&at| tracks[at].urn.clone()).collect();
                if !matches!(self.backend, Backend::Relay(_)) || list == List::Downloads {
                    return self.shuffle_from(&list, &urns[0]);
                }
                let round = self.shuffle_round;
                let quickest = self.backend.clone().quickest(urns.clone());
                return Task::perform(quickest, move |at| {
                    Message::ShuffleFrom(round, list.clone(), urns[at].clone())
                });
            }
            Message::ShuffleFrom(round, list, urn) => {
                if round == self.shuffle_round {
                    return self.shuffle_from(&list, &urn);
                }
            }
            Message::Filter(text) => {
                self.filter = text;
                // The songs further down count too.
                let far =
                    matches!(self.page, Page::Likes | Page::Library) && self.likes_next.is_some();
                let rest = if far && !self.filter.is_empty() {
                    self.all_likes = true;
                    self.update(Message::MoreLikes)
                } else {
                    Task::none()
                };
                return Task::batch([self.scroll_up(), self.covers_near(), rest]);
            }
            Message::PlayNext(track) => {
                self.popup = None;
                if self.player.queue.is_empty() {
                    self.player.queue.set(&[track], 0);
                    self.playing_from = None;
                    return self.start(None);
                }
                self.say(format!("{} plays next", track.title));
                self.player.queue.insert_next(track);
                return self.prepare_next();
            }
            Message::Toggle => match self.player.phase {
                Phase::Idle if self.player.queue.current().is_some() => return self.start(None),
                Phase::Idle => return self.update(Message::PlayAll(List::Likes, false)),
                _ => self.player.toggle(),
            },
            Message::Next => {
                self.failures = 0;
                return self.advance(true, None);
            }
            Message::Previous => {
                self.failures = 0;
                if self.player.position() > 3.0 || !self.player.queue.back() {
                    self.seek(0.0);
                } else {
                    return self.start(None);
                }
            }
            Message::Jump(place) => {
                if self.player.queue.jump(place) {
                    return self.start(None);
                }
            }
            Message::SeekDrag(position) => {
                self.dragging = Some(position);
                if let Some(peek) = &mut self.peek {
                    peek.at = position;
                }
            }
            Message::SeekEnd => {
                if let Some(position) = self.dragging.take() {
                    self.seek(position);
                }
            }
            Message::SeekTo(position) => self.seek(position),
            Message::Volume(volume) => {
                self.muted = None;
                self.settings.volume = volume;
                self.player.apply(&self.settings);
            }
            Message::VolumeEnd => self.save(),
            Message::Mute => {
                self.settings.volume = match self.muted.take() {
                    Some(volume) => volume,
                    None => {
                        self.muted = Some(self.settings.volume);
                        0.0
                    }
                };
                self.player.apply(&self.settings);
            }
            Message::Shuffle => {
                self.player.queue.toggle_shuffle();
                let next = self.prepare_next();
                return Task::batch([next, self.shuffle_all()]);
            }
            Message::Repeat => {
                self.player.queue.repeat = self.player.queue.repeat.cycle();
                return self.prepare_next();
            }
            Message::Fetched(urn, Ok(audio)) => {
                let waiting = self.player.phase == Phase::Loading
                    && self.player.is_current(&urn)
                    && !self.player.is_opening();
                let peaks = self.measure(&urn, &audio);
                self.player.fetched(&urn, audio);
                if let Some(load) = self.player.load(None).filter(|_| waiting) {
                    return Task::batch([run(load), peaks]);
                }
                if matches!(self.player.phase, Phase::Playing | Phase::Paused) {
                    return Task::batch([peaks, self.look_ahead()]);
                }
                return peaks;
            }
            Message::Fetched(urn, Err(error)) => {
                if !self.player.lost(&urn) {
                    return Task::none();
                }
                let current = self.player.is_current(&urn);
                if error == Error::SignedOut {
                    self.player.stop();
                    self.failed(&error);
                } else if current && self.player.phase == Phase::Loading {
                    return self.playback_failed(error.to_string());
                } else if current && self.player.phase == Phase::Playing {
                    self.say("The connection broke, so this song ends early");
                }
            }
            Message::Loaded(generation, result) => {
                if generation != self.player.generation {
                    return Task::none();
                }
                match result {
                    Ok(duration) => {
                        self.failures = 0;
                        self.remember();
                        self.player.loaded(duration);
                        return self.prepare_next();
                    }
                    Err(error) => {
                        tracing::warn!("decode: {error}");
                        if self.player.not_opened() {
                            return Task::none();
                        }
                        return self.playback_failed("this audio can't be played".into());
                    }
                }
            }
            Message::Autoplay(generation, result) => {
                if let Ok(tracks) = result
                    && generation == self.player.generation
                {
                    let task = self.covers(&tracks);
                    if self.player.queue.extend(tracks) {
                        return Task::batch([task, self.prepare_next()]);
                    }
                }
            }
            Message::LyricsReady(urn, lyrics) => {
                if self.player.is_current(&urn) {
                    self.lyrics = lyrics;
                }
            }
            Message::Artwork(key, art) => {
                let current = self.player.queue.current().and_then(Track::artwork);
                if key.1 == art::Size::Large && current == Some(key.0.as_str()) {
                    // Only now there are colours to change to.
                    self.art_fade = fade_in();
                }
                self.gallery.insert(key, art);
            }
            Message::Shape(track, peaks) => {
                self.shaping.remove(&track.urn);
                if peaks.is_some() {
                    return self.update(Message::Peaks(track.urn, peaks));
                }
                if !track.is_blocked() && self.peaks(&track.urn).is_none() {
                    return self.fetch(track);
                }
            }
            Message::Aim(urn, seconds) => self.aimed = Some((urn, seconds)),
            Message::AimEnd => {
                if let Some((urn, seconds)) = self.aimed.take() {
                    return self.update(Message::PlayAt(urn, seconds));
                }
            }
            Message::PlayAt(urn, seconds) => {
                if self.player.is_shown() && self.player.is_current(&urn) {
                    self.seek(seconds);
                    return Task::none();
                }
                let list = List::Song(urn);
                if let Some(track) = self.list(&list).first().cloned() {
                    if !track.is_blocked() {
                        self.player.begin_at(&track, seconds);
                    }
                    return self.play(&list, 0);
                }
            }
            Message::Point(comment) => self.pointed = comment,
            Message::Peaks(urn, peaks) => {
                if self.peaks(&urn).is_some() {
                    return Task::none();
                }
                // The current song, the ones loaded ahead and the open one always keep theirs.
                if self.peaks.len() > 30 {
                    let open = |of: &str| matches!(&self.page, Page::Song(urn) if urn == of);
                    let old = |(of, _): &(String, Peaks)| !self.player.is_near(of) && !open(of);
                    if let Some(old) = self.peaks.iter().position(old) {
                        self.peaks.remove(old);
                    }
                }
                self.peaks.extend(peaks.map(|peaks| (urn, peaks)));
            }

            Message::Like(track) => {
                self.popup = None;
                if track.is_local() || self.user().is_none() {
                    return Task::none();
                }
                let liked = !self.liked.contains(&track.urn);
                self.set_liked(&track, liked);
                return Task::perform(
                    self.backend.clone().set_liked(track.urn.clone(), liked),
                    move |result| Message::LikeDone(track.clone(), liked, result),
                );
            }
            Message::LikeDone(track, liked, Err(error)) => {
                self.set_liked(&track, !liked);
                self.failed(&error);
            }
            Message::LikeDone(..) => self.sync_soon(),
            Message::PlaylistName(text) => self.playlist_name = text,
            Message::CreatePlaylist(track) => {
                let title = self.playlist_name.trim().to_owned();
                if !title.is_empty() {
                    self.popup = None;
                    return Task::perform(
                        self.backend.clone().create_playlist(title),
                        move |result| Message::PlaylistCreated(track.clone(), result),
                    );
                }
            }
            Message::PlaylistCreated(track, Ok(playlist)) => {
                self.playlist_name.clear();
                if let Remote::Ready(playlists) = &mut self.playlists {
                    playlists.insert(0, playlist.clone());
                }
                match track {
                    Some(track) => {
                        return self.update(Message::SetInPlaylist(playlist, track, true));
                    }
                    None => self.say(format!("Created {}", playlist.title)),
                }
            }
            Message::PlaylistCreated(_, Err(error)) => self.failed(&error),
            Message::SetInPlaylist(playlist, track, add) => {
                self.popup = None;
                let urn = playlist.urn.clone();
                return Task::perform(
                    self.backend.clone().edit_playlist(playlist, track.urn, add),
                    move |result| Message::PlaylistEdited(urn.clone(), add, result),
                );
            }
            Message::PlaylistEdited(urn, add, Ok(())) => {
                self.say(if add {
                    "Added to the playlist"
                } else {
                    "Removed from the playlist"
                });
                return Task::batch([self.load_playlist(urn), self.load_playlists()]);
            }
            Message::PlaylistEdited(_, _, Err(error)) => self.failed(&error),
            Message::RenameText(text) => {
                if let Some(Popup::Rename(_, title)) = &mut self.popup {
                    *title = text;
                }
            }
            Message::RenameSave => {
                if let Some(Popup::Rename(playlist, title)) = self.popup.take() {
                    let title = title.trim().to_owned();
                    if title.is_empty() || title == playlist.title {
                        return Task::none();
                    }
                    let urn = playlist.urn;
                    let task = self
                        .backend
                        .clone()
                        .rename_playlist(urn.clone(), title.clone());
                    return Task::perform(task, move |result| {
                        Message::Renamed(urn.clone(), title.clone(), result)
                    });
                }
            }
            Message::Renamed(urn, title, Ok(())) => {
                if let Remote::Ready(playlists) = &mut self.playlists
                    && let Some(playlist) =
                        playlists.iter_mut().find(|playlist| playlist.urn == urn)
                {
                    playlist.title = title;
                }
            }
            Message::Renamed(_, _, Err(error)) => self.failed(&error),

            Message::ProfileName(text) => {
                if let Some(Popup::Profile(name)) = &mut self.popup {
                    *name = text;
                }
            }
            Message::ProfileSave => {
                let (Some(Popup::Profile(name)), Some(user)) = (self.popup.take(), self.user())
                else {
                    return Task::none();
                };
                let name = name.trim().to_owned();
                if name.is_empty() || name == user.username {
                    return Task::none();
                }
                // The address of the profile stays as it is.
                let handle = user
                    .permalink_url
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                return Task::perform(
                    self.backend.clone().edit_profile(name, handle),
                    Message::ProfileSaved,
                );
            }
            Message::ProfileSaved(Ok(())) => {
                self.say("Your profile is updated");
                return Task::perform(self.backend.clone().me(), Message::Me);
            }
            Message::ProfileSaved(Err(error)) => self.failed(&error),
            Message::ChoosePicture => {
                return Task::perform(
                    async {
                        let file = rfd::AsyncFileDialog::new()
                            .add_filter("Picture", &["jpg", "jpeg", "png"])
                            .pick_file()
                            .await?;
                        Some(file.read().await)
                    },
                    Message::PictureChosen,
                );
            }
            Message::PictureChosen(None) => {}
            Message::PictureChosen(Some(picture)) => {
                self.popup = None;
                return Task::perform(
                    self.backend.clone().set_picture(picture),
                    Message::ProfileSaved,
                );
            }

            Message::Import => {
                return Task::perform(
                    rfd::AsyncFileDialog::new()
                        .add_filter("Audio", &local::EXTENSIONS)
                        .pick_files(),
                    |files| {
                        let files = files.unwrap_or_default();
                        Message::ImportFiles(
                            files.iter().map(|file| file.path().to_owned()).collect(),
                        )
                    },
                );
            }
            Message::ImportFiles(files) => {
                if files.is_empty() {
                    return Task::none();
                }
                let folder = self.settings.music_dir.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || local::import(&folder, &files))
                            .await
                            .map_err(|error| error.to_string())?
                            .map_err(|error| error.to_string())
                    },
                    Message::Imported,
                );
            }
            Message::Imported(Ok(0)) => {
                self.say("Nothing to import. MP3, M4A, FLAC, OGG and WAV files work")
            }
            Message::Imported(Ok(count)) => {
                self.say(if count == 1 {
                    "Imported 1 track".into()
                } else {
                    format!("Imported {count} tracks")
                });
                return self.go(Page::Downloads);
            }
            Message::Imported(Err(error)) => self.say(format!("Import stopped: {error}")),
            Message::Scanned(tracks) => {
                self.downloads = tracks;
                let tracks = self.downloads.clone();
                return self.covers(&tracks);
            }
            Message::OpenFolder => {
                let folder = &self.settings.music_dir;
                if std::fs::create_dir_all(folder)
                    .and_then(|()| open::that_detached(folder))
                    .is_err()
                {
                    self.say("Couldn't open the music folder");
                }
            }
            Message::ChooseFolder => {
                return Task::perform(rfd::AsyncFileDialog::new().pick_folder(), |folder| {
                    Message::FolderChosen(folder.map(|folder| folder.path().to_owned()))
                });
            }
            Message::FolderChosen(Some(folder)) => {
                self.settings.music_dir = folder;
                self.save();
                return self.scan();
            }
            Message::FolderChosen(None) => {}
            Message::OpenLink(url) => {
                self.popup = None;
                if url.starts_with("https://") && open::that_detached(&url).is_err() {
                    self.say("Couldn't open your browser");
                }
            }

            Message::Crossfade(seconds) => {
                self.settings.crossfade = seconds;
                self.save();
            }
            Message::Normalize(on) => {
                self.settings.normalize = on;
                self.apply();
            }
            Message::Equalizer(equalizer) => {
                self.settings.equalizer = equalizer;
                self.apply();
            }
            Message::LyricsOn(on) => {
                self.settings.lyrics = on;
                self.save();
                if let Some(track) = self.player.queue.current().cloned() {
                    return self.fetch_lyrics(&track);
                }
            }
            Message::AutoplayOn(on) => {
                self.settings.autoplay = on;
                self.save();
            }
            Message::UpdatesOn(on) => {
                self.settings.check_updates = on;
                self.save();
            }
            Message::CheckUpdate => {
                self.update = updater::State::Checking;
                return Task::perform(updater::check(self.http.clone()), Message::UpdateChecked);
            }
            Message::UpdateChecked(result) => {
                self.update = match result {
                    Ok(Some(update)) => updater::State::Available(update),
                    Ok(None) => updater::State::Current,
                    Err(error) => updater::State::Failed(error),
                };
            }
            Message::InstallUpdate => {
                if let updater::State::Available(update) = self.update.clone() {
                    self.update = updater::State::Installing;
                    return Task::perform(
                        updater::install(self.http.clone(), update),
                        Message::UpdateInstalled,
                    );
                }
            }
            Message::UpdateInstalled(result) => {
                self.update = match result {
                    Ok(app) => updater::State::Restart(app),
                    Err(error) => updater::State::Failed(error),
                };
            }
            Message::Relaunch => {
                if let updater::State::Restart(app) = &self.update {
                    match updater::relaunch(app) {
                        Ok(()) => return iced::exit(),
                        Err(_) => self.say("Please quit and open the app again"),
                    }
                }
            }

            Message::Tour(step) => return crate::tour::step(self, step),
            Message::Shot(step, shot) => return crate::tour::save(self, step, shot),
        }
        Task::none()
    }

    fn save(&self) {
        if !matches!(self.backend, Backend::Demo) {
            self.settings.save();
        }
    }

    fn apply(&self) {
        self.player.apply(&self.settings);
        self.save();
    }
}

/// Keys, mouse buttons and window events that work everywhere.
pub fn heard(event: iced::Event, status: event::Status) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            let global = modifiers.command() || key == Key::Named(Named::Escape);
            (status == event::Status::Ignored || global).then_some(Message::Key(key, modifiers))
        }
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::Back),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
            Some(Message::Forward)
        }
        iced::Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
        iced::Event::Window(window::Event::Focused) => Some(Message::Focused),
        iced::Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::ImportFiles(vec![path]))
        }
        _ => None,
    }
}

fn run(load: crate::player::Load) -> Task<Message> {
    let generation = load.generation;
    Task::perform(load.run(), move |result| {
        Message::Loaded(generation, result)
    })
}

fn client(credentials: Credentials, secrets: &Secrets) -> Client {
    let base = secrets.clone();
    Client::new(credentials, secrets.tokens.clone(), move |tokens| {
        let secrets = Secrets {
            tokens: tokens.cloned(),
            ..base.clone()
        };
        if let Err(error) = secrets.save() {
            tracing::warn!("keychain: {error}");
        }
    })
}

fn relay(session: Option<String>) -> Relay {
    Relay::new(session, |session| {
        let secrets = Secrets {
            relay: session.map(str::to_owned),
            ..Secrets::default()
        };
        if let Err(error) = secrets.save() {
            tracing::warn!("keychain: {error}");
        }
    })
}
