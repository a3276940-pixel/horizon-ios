//! iOS glue the game's crates can't do themselves (they forbid `unsafe`):
//!
//! - the launcher (Amethyst-style, native UIKit): account, game folder, version, renderer,
//!   controls and quick play, then Play, which hands the game a command line as Horizon's
//!   desktop launcher does;
//! - the game folder the player picks with the Files picker, kept across launches, so
//!   Horizon plays from an existing Minecraft folder (a PojavLauncher / Amethyst instance) in
//!   place instead of a copy;
//! - the in-game runtime menu and haptic taps for the touch controls.
//!
//! Elsewhere the UI functions do nothing and [`LAUNCHER`] is false.

pub mod embed;
pub mod host;
pub mod settings;

use settings::LauncherSettings;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The game starts from the launcher (iOS).
pub const LAUNCHER: bool = cfg!(target_os = "ios");

/// Play's command line, waiting for the game to take it.
static PLAY: Mutex<Option<Vec<String>>> = Mutex::new(None);
static QUIT: AtomicBool = AtomicBool::new(false);

/// Where the picked folder is remembered: a bookmark in the app's own Documents folder.
fn bookmark_file(documents: &Path) -> PathBuf {
    documents.join("game-folder.bookmark")
}

/// The app's own Documents folder (`$HOME/Documents`).
pub fn documents() -> PathBuf {
    std::env::var_os("HOME")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("Documents")
}

/// A launcher's home holds its game folders under `instances/`: play from `default` (or the
/// only one).
pub fn game_folder_in(picked: &Path) -> PathBuf {
    let instances = picked.join("instances");
    if instances.join("default").is_dir() {
        return instances.join("default");
    }
    let only: Vec<PathBuf> = std::fs::read_dir(&instances)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    match only.as_slice() {
        [one] => one.clone(),
        _ => picked.to_owned(),
    }
}

/// Before anything else runs: open the folder picked last time, if any, and make it the game
/// folder (`HORIZON_HOME`). Returns it.
pub fn restore_game_folder() -> Option<PathBuf> {
    let dir = imp::resolve(&bookmark_file(&documents()))?;
    let game = game_folder_in(&dir);
    // SAFETY: called first thing in `main`, before any other thread exists.
    unsafe { std::env::set_var("HORIZON_HOME", &game) };
    Some(game)
}

/// The launcher's settings, for the touch controls.
pub fn launcher_settings() -> LauncherSettings {
    LauncherSettings::load(&documents())
}

/// Show the launcher (iOS) over the window the game made for it.
pub fn show_launcher() {
    imp::show_launcher();
}

/// Play's command line, once: the game folder is the working folder by then.
pub fn take_launch() -> Option<Vec<String>> {
    PLAY.lock().ok()?.take()
}

/// The launcher's Quit.
pub fn quit_requested() -> bool {
    QUIT.load(Ordering::Relaxed)
}

/// The game couldn't start with the launcher's choices: say why and show the launcher again.
pub fn launch_failed(message: &str) {
    imp::launch_failed(message);
}

/// Play: remember the choices, move into the game folder, give the game its options.
fn play(s: &LauncherSettings, game: &Path) -> Result<(), String> {
    let docs = documents();
    s.save(&docs);
    let info = settings::scan(game, &docs);
    let resources = info.resources.ok_or(
        "No game resources. Prepare them on a computer with horizon-prepare and copy the folder \
         into Horizon's own folder (Files › On My iPad › Horizon) or the game folder, named \
         \u{201c}resources\u{201d}.",
    )?;
    std::fs::create_dir_all(game).map_err(|e| format!("{}: {e}", game.display()))?;
    std::env::set_current_dir(game).map_err(|e| format!("{}: {e}", game.display()))?;
    // SAFETY: the launcher runs before the game starts any thread that reads it.
    unsafe { std::env::set_var("HORIZON_HOME", game) };
    s.write_options(game);
    if let Ok(mut p) = PLAY.lock() {
        *p = Some(s.args(&resources));
    }
    Ok(())
}

/// Pojav's runtime menu: choose a Minecraft folder to play from, go back to the app's own
/// folder, or quit (the choice applies from the next start).
pub fn show_menu() {
    imp::show_menu();
}

/// A light (button, tap) or medium (long press) haptic tap.
pub fn haptic(medium: bool) {
    imp::haptic(medium);
}

#[cfg(not(target_os = "ios"))]
mod imp {
    use std::path::{Path, PathBuf};
    pub fn resolve(_: &Path) -> Option<PathBuf> {
        None
    }
    pub fn show_launcher() {
        // Nothing to show: a desktop build is started by Horizon's own launcher.
        let _ = super::play;
    }
    pub fn launch_failed(_: &str) {}
    pub fn show_menu() {}
    pub fn haptic(_: bool) {}
}

#[cfg(target_os = "ios")]
mod imp {
    use super::settings::{self, LauncherSettings};
    use super::{QUIT, bookmark_file, documents, game_folder_in, play};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::{
        NSArray, NSData, NSString, NSURL, NSURLBookmarkCreationOptions,
        NSURLBookmarkResolutionOptions,
    };
    use objc2_ui_kit::{
        NSLayoutConstraint, UIAlertAction, UIAlertActionStyle, UIAlertController,
        UIAlertControllerStyle, UIApplication, UIButton, UIButtonConfiguration, UIColor,
        UIControlEvents, UIControlState, UIDocumentPickerDelegate, UIDocumentPickerViewController,
        UIFont, UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UILabel, UILayoutConstraintAxis,
        UIModalPresentationStyle, UIScrollView, UIScrollViewKeyboardDismissMode,
        UISegmentedControl, UISlider, UIStackView, UISwitch, UITextBorderStyle, UITextField,
        UITextInputTraits, UIUserInterfaceStyle, UIView, UIViewController,
    };
    use objc2_uniform_type_identifiers::{UTType, UTTypeFolder, UTTypeJSON};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    pub fn resolve(file: &Path) -> Option<PathBuf> {
        let bytes = std::fs::read(file).ok()?;
        let data = NSData::with_bytes(&bytes);
        let mut stale = Bool::NO;
        // SAFETY: a bookmark this app made; `stale` outlives the call.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &data,
                NSURLBookmarkResolutionOptions::empty(),
                None,
                &mut stale,
            )
        }
        .ok()?;
        // Kept open for the life of the app.
        // SAFETY: a URL the user granted through the picker.
        if !unsafe { url.startAccessingSecurityScopedResource() } {
            return None;
        }
        if stale.as_bool() {
            save(&url, file);
        }
        Some(PathBuf::from(url.path()?.to_string()))
    }

    fn save(url: &NSURL, file: &Path) {
        let data = url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::empty(),
            None,
            None,
        );
        if let Ok(data) = data {
            let _ = std::fs::write(file, data.to_vec());
        }
    }

    /// The launcher's controls, read back at Play.
    struct Ui {
        controller: Retained<UIViewController>,
        game: PathBuf,
        username: Retained<UITextField>,
        server: Retained<UITextField>,
        folder: Retained<UILabel>,
        status: Retained<UILabel>,
        layout: Retained<UIButton>,
        world: Retained<UIButton>,
        distance: Retained<UISlider>,
        distance_label: Retained<UILabel>,
        fps: Retained<UISegmentedControl>,
        gui: Retained<UISegmentedControl>,
        button_scale: Retained<UISlider>,
        button_label: Retained<UILabel>,
        press: Retained<UISlider>,
        press_label: Retained<UILabel>,
        haptics: Retained<UISwitch>,
        settings: LauncherSettings,
        /// Answers the controls; they only hold it weakly.
        _target: Retained<Target>,
    }

    thread_local! {
        static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
        /// The picker's delegate (the picker only holds it weakly).
        static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
    }

    const FPS: [u32; 4] = [30, 60, 120, 0];

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "HorizonFolderPickerDelegate"]
        struct PickerDelegate;

        unsafe impl NSObjectProtocol for PickerDelegate {}

        unsafe impl UIDocumentPickerDelegate for PickerDelegate {
            #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
            fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
                let mtm = MainThreadMarker::from(self);
                if let Some(url) = urls.firstObject() {
                    // SAFETY: the item the user just picked.
                    let opened = unsafe { url.startAccessingSecurityScopedResource() };
                    let Some(path) = url.path().map(|p| PathBuf::from(p.to_string())) else {
                        return;
                    };
                    if url.hasDirectoryPath() {
                        save(&url, &bookmark_file(&documents()));
                        folder_chosen(mtm, game_folder_in(&path));
                    } else {
                        import_layout(mtm, &path);
                        if opened {
                            // SAFETY: balanced with the start above.
                            unsafe { url.stopAccessingSecurityScopedResource() };
                        }
                    }
                }
            }
        }
    );

    impl PickerDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject's init.
            unsafe { msg_send![super(this), init] }
        }
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "HorizonLauncherTarget"]
        struct Target;

        impl Target {
            #[unsafe(method(play:))]
            fn play_pressed(&self, _sender: &AnyObject) {
                on_play(MainThreadMarker::from(self));
            }
            #[unsafe(method(chooseFolder:))]
            fn choose_folder(&self, _sender: &AnyObject) {
                pick(MainThreadMarker::from(self), true);
            }
            #[unsafe(method(ownFolder:))]
            fn own_folder(&self, _sender: &AnyObject) {
                let _ = std::fs::remove_file(bookmark_file(&documents()));
                folder_chosen(MainThreadMarker::from(self), documents());
            }
            #[unsafe(method(chooseLayout:))]
            fn choose_layout(&self, _sender: &AnyObject) {
                layout_menu(MainThreadMarker::from(self));
            }
            #[unsafe(method(chooseWorld:))]
            fn choose_world(&self, _sender: &AnyObject) {
                world_menu(MainThreadMarker::from(self));
            }
            #[unsafe(method(changed:))]
            fn changed(&self, _sender: &AnyObject) {
                refresh_values();
            }
            #[unsafe(method(quit:))]
            fn quit(&self, _sender: &AnyObject) {
                QUIT.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    );

    impl Target {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject's init.
            unsafe { msg_send![super(this), init] }
        }
    }

    fn root(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
        #[allow(deprecated)]
        let window = UIApplication::sharedApplication(mtm).keyWindow()?;
        window.rootViewController()
    }

    /// The view controller on top: the launcher while it shows, else the window's root.
    fn top(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
        let mut vc = root(mtm)?;
        while let Some(next) = vc.presentedViewController() {
            vc = next;
        }
        Some(vc)
    }

    fn present(mtm: MainThreadMarker, vc: &UIViewController) {
        if let Some(top) = top(mtm) {
            top.presentViewController_animated_completion(vc, true, None);
        }
    }

    fn alert(mtm: MainThreadMarker, title: &str, message: &str) {
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str(title)),
            Some(&NSString::from_str(message)),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        a.addAction(&action(mtm, "OK", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    fn action(
        mtm: MainThreadMarker,
        title: &str,
        style: UIAlertActionStyle,
        f: impl Fn() + 'static,
    ) -> Retained<UIAlertAction> {
        let block = RcBlock::new(move |_: std::ptr::NonNull<UIAlertAction>| f());
        UIAlertAction::actionWithTitle_style_handler(
            Some(&NSString::from_str(title)),
            style,
            Some(&block),
            mtm,
        )
    }

    /// The Files picker: a folder to play from, or a control layout to import.
    fn pick(mtm: MainThreadMarker, folder: bool) {
        // SAFETY: UTType constants.
        let ty: &UTType = unsafe { if folder { UTTypeFolder } else { UTTypeJSON } };
        let types = NSArray::from_slice(&[ty]);
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes(
            UIDocumentPickerViewController::alloc(mtm),
            &types,
        );
        let delegate = PickerDelegate::new(mtm);
        // The picker holds its delegate weakly: DELEGATE keeps it alive.
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
        present(mtm, &picker);
    }

    fn folder_chosen(mtm: MainThreadMarker, game: PathBuf) {
        let launcher = UI.with(|ui| {
            let mut ui = ui.borrow_mut();
            let Some(ui) = ui.as_mut() else { return false };
            ui.game = game.clone();
            true
        });
        if launcher {
            refresh_folder();
        } else {
            let name = game
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            alert(
                mtm,
                "Game folder chosen",
                &format!("Horizon will play from \u{201c}{name}\u{201d} from the next start."),
            );
        }
    }

    fn import_layout(mtm: MainThreadMarker, path: &Path) {
        let dir = documents().join("controlmap");
        let name = path.file_name().map_or_else(
            || "imported.json".into(),
            |n| n.to_string_lossy().into_owned(),
        );
        let result = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::copy(path, dir.join(&name)))
            .map_err(|e| e.to_string())
            .and_then(|_| {
                let text = std::fs::read_to_string(dir.join(&name)).map_err(|e| e.to_string())?;
                if text.contains("mGameMappingList") {
                    return Err("this is a game controller mapping, not a touch layout".into());
                }
                Ok(())
            });
        match result {
            Ok(()) => {
                UI.with(|ui| {
                    if let Some(ui) = ui.borrow_mut().as_mut() {
                        ui.settings.layout = name.clone();
                    }
                });
                refresh_folder();
            }
            Err(e) => alert(mtm, "Couldn't import the layout", &e),
        }
    }

    fn layout_menu(mtm: MainThreadMarker) {
        let Some(game) = UI.with(|ui| ui.borrow().as_ref().map(|u| u.game.clone())) else {
            return;
        };
        let info = settings::scan(&game, &documents());
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str("Control layout")),
            Some(&NSString::from_str(
                "PojavLauncher / Amethyst layouts from the game folder's controlmap, its \
                 launcher's, and Horizon's own.",
            )),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        let set = |name: String| {
            move || {
                UI.with(|ui| {
                    if let Some(ui) = ui.borrow_mut().as_mut() {
                        ui.settings.layout = name.clone();
                    }
                });
                refresh_folder();
            }
        };
        a.addAction(&action(
            mtm,
            "Pojav's default",
            UIAlertActionStyle::Default,
            set("-".into()),
        ));
        for (name, _) in info.layouts {
            a.addAction(&action(
                mtm,
                &name,
                UIAlertActionStyle::Default,
                set(name.clone()),
            ));
        }
        a.addAction(&action(
            mtm,
            "Import…",
            UIAlertActionStyle::Default,
            move || pick(mtm, false),
        ));
        a.addAction(&action(mtm, "Cancel", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    fn world_menu(mtm: MainThreadMarker) {
        let Some(game) = UI.with(|ui| ui.borrow().as_ref().map(|u| u.game.clone())) else {
            return;
        };
        let info = settings::scan(&game, &documents());
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str("Open at start")),
            None,
            UIAlertControllerStyle::Alert,
            mtm,
        );
        let set = |name: String| {
            move || {
                UI.with(|ui| {
                    if let Some(ui) = ui.borrow_mut().as_mut() {
                        ui.settings.quick_world = name.clone();
                    }
                });
                refresh_folder();
            }
        };
        a.addAction(&action(
            mtm,
            "Title screen",
            UIAlertActionStyle::Default,
            set(String::new()),
        ));
        for name in info.saves {
            a.addAction(&action(
                mtm,
                &name,
                UIAlertActionStyle::Default,
                set(name.clone()),
            ));
        }
        a.addAction(&action(mtm, "Cancel", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    fn text(s: &str) -> Retained<NSString> {
        NSString::from_str(s)
    }

    fn label(
        mtm: MainThreadMarker,
        s: &str,
        size: f64,
        bold: bool,
        dim: bool,
    ) -> Retained<UILabel> {
        let l = UILabel::new(mtm);
        l.setText(Some(&text(s)));
        let font = if bold {
            UIFont::boldSystemFontOfSize(size)
        } else {
            UIFont::systemFontOfSize(size)
        };
        // SAFETY: a system font and colour, set on the main thread.
        unsafe { l.setFont(Some(&font)) };
        let color = if dim {
            UIColor::secondaryLabelColor()
        } else {
            UIColor::labelColor()
        };
        unsafe { l.setTextColor(Some(&color)) };
        l.setNumberOfLines(0);
        l
    }

    fn button(
        mtm: MainThreadMarker,
        title: &str,
        prominent: bool,
        target: &Target,
        action: objc2::runtime::Sel,
    ) -> Retained<UIButton> {
        let config = if prominent {
            UIButtonConfiguration::filledButtonConfiguration(mtm)
        } else {
            UIButtonConfiguration::grayButtonConfiguration(mtm)
        };
        config.setTitle(Some(&text(title)));
        let b = UIButton::buttonWithConfiguration_primaryAction(&config, None);
        // SAFETY: the target outlives the launcher (kept in UI) and answers `action`.
        unsafe {
            b.addTarget_action_forControlEvents(
                Some(target),
                action,
                UIControlEvents::TouchUpInside,
            )
        };
        b
    }

    fn set_title(b: &UIButton, title: &str) {
        b.setTitle_forState(Some(&text(title)), UIControlState::Normal);
        if let Some(c) = b.configuration() {
            c.setTitle(Some(&text(title)));
            b.setConfiguration(Some(&c));
        }
    }

    fn slider(
        mtm: MainThreadMarker,
        min: f32,
        max: f32,
        value: f32,
        target: &Target,
    ) -> Retained<UISlider> {
        let s = UISlider::new(mtm);
        s.setMinimumValue(min);
        s.setMaximumValue(max);
        s.setValue(value);
        // SAFETY: as for buttons.
        unsafe {
            s.addTarget_action_forControlEvents(
                Some(target),
                sel!(changed:),
                UIControlEvents::ValueChanged,
            )
        };
        s
    }

    fn segments(
        mtm: MainThreadMarker,
        items: &[&str],
        selected: usize,
    ) -> Retained<UISegmentedControl> {
        let titles: Vec<Retained<NSString>> = items.iter().map(|s| text(s)).collect();
        let refs: Vec<&NSString> = titles.iter().map(|t| &**t).collect();
        let array = NSArray::from_slice(&refs);
        // SAFETY: an array of strings, as initWithItems: takes.
        let s = unsafe {
            UISegmentedControl::initWithItems(
                UISegmentedControl::alloc(mtm),
                Some(Retained::cast_unchecked::<NSArray>(array).as_ref()),
            )
        };
        s.setSelectedSegmentIndex(selected as isize);
        s
    }

    fn field(mtm: MainThreadMarker, value: &str, placeholder: &str) -> Retained<UITextField> {
        let f = UITextField::new(mtm);
        f.setBorderStyle(UITextBorderStyle::RoundedRect);
        f.setText(Some(&text(value)));
        f.setPlaceholder(Some(&text(placeholder)));
        f.setAutocorrectionType(objc2_ui_kit::UITextAutocorrectionType::No);
        f.setAutocapitalizationType(objc2_ui_kit::UITextAutocapitalizationType::None);
        f
    }

    fn stack(
        mtm: MainThreadMarker,
        views: &[&UIView],
        spacing: f64,
        vertical: bool,
    ) -> Retained<UIStackView> {
        let s = UIStackView::new(mtm);
        s.setAxis(if vertical {
            UILayoutConstraintAxis::Vertical
        } else {
            UILayoutConstraintAxis::Horizontal
        });
        s.setSpacing(spacing);
        for v in views {
            s.addArrangedSubview(v);
        }
        s
    }

    pub fn show_launcher() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let docs = documents();
        let settings = LauncherSettings::load(&docs);
        let game = std::env::current_dir().unwrap_or_else(|_| docs.clone());
        let target = Target::new(mtm);
        let vc = UIViewController::new(mtm);
        vc.setOverrideUserInterfaceStyle(UIUserInterfaceStyle::Dark);
        vc.setModalPresentationStyle(UIModalPresentationStyle::FullScreen);
        let Some(view) = vc.view() else { return };
        view.setBackgroundColor(Some(&UIColor::colorWithRed_green_blue_alpha(
            0.08, 0.08, 0.10, 1.0,
        )));

        let title = label(mtm, "Horizon", 40.0, true, false);
        let subtitle = label(
            mtm,
            "Minecraft: Java Edition 1.21.5 in Rust · offline · not affiliated with Mojang",
            15.0,
            false,
            true,
        );

        let username = field(mtm, &settings.username, "Player name (offline)");

        let folder = label(mtm, "", 15.0, false, false);
        let status = label(mtm, "", 13.0, false, true);
        let choose = button(
            mtm,
            "Choose Minecraft folder…",
            false,
            &target,
            sel!(chooseFolder:),
        );
        let own = button(
            mtm,
            "Use Horizon's own folder",
            false,
            &target,
            sel!(ownFolder:),
        );

        let version = label(
            mtm,
            "Minecraft 1.21.5 (Horizon's only version: the game is a rewrite of it)",
            15.0,
            false,
            false,
        );
        let renderer = label(mtm, "Metal (wgpu), the iPad's GPU", 15.0, false, false);
        let distance_label = label(mtm, "", 15.0, false, false);
        let distance = slider(mtm, 2.0, 32.0, settings.render_distance as f32, &target);
        let fps = segments(
            mtm,
            &["30 FPS", "60 FPS", "120 FPS", "Unlimited"],
            FPS.iter().position(|&f| f == settings.max_fps).unwrap_or(1),
        );
        let gui = segments(
            mtm,
            &["Auto", "1", "2", "3", "4", "5", "6"],
            settings.gui_scale.min(6) as usize,
        );

        let layout = button(mtm, "", false, &target, sel!(chooseLayout:));
        let button_label = label(mtm, "", 15.0, false, false);
        let button_scale = slider(mtm, 50.0, 200.0, settings.button_scale as f32, &target);
        let press_label = label(mtm, "", 15.0, false, false);
        let press = slider(mtm, 150.0, 1000.0, settings.press_ms as f32, &target);
        let haptics = UISwitch::new(mtm);
        haptics.setOn(settings.haptics);
        let haptics_row = stack(
            mtm,
            &[&label(mtm, "Haptic taps", 15.0, false, false), &haptics],
            12.0,
            false,
        );

        let world = button(mtm, "", false, &target, sel!(chooseWorld:));
        let server = field(
            mtm,
            &settings.quick_server,
            "Server address to join at start",
        );

        let play_button = button(mtm, "Play", true, &target, sel!(play:));
        let quit = button(mtm, "Quit", false, &target, sel!(quit:));

        let section = |name: &str| label(mtm, name, 20.0, true, false);
        let section_views: [&UIView; 28] = [
            &title,
            &subtitle,
            &section("Account"),
            &username,
            &section("Game folder"),
            &folder,
            &status,
            &stack(mtm, &[&choose, &own], 12.0, false),
            &section("Version"),
            &version,
            &section("Renderer"),
            &renderer,
            &distance_label,
            &distance,
            &fps,
            &label(mtm, "GUI scale", 15.0, false, false),
            &gui,
            &section("Controls"),
            &layout,
            &button_label,
            &button_scale,
            &press_label,
            &press,
            &haptics_row,
            &section("Quick play"),
            &world,
            &server,
            &stack(mtm, &[&play_button, &quit], 12.0, false),
        ];
        let refs: Vec<&UIView> = section_views.to_vec();
        let content = stack(mtm, &refs, 12.0, true);
        content.setTranslatesAutoresizingMaskIntoConstraints(false);
        let scroll = UIScrollView::new(mtm);
        scroll.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::Interactive);
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.addSubview(&content);
        view.addSubview(&scroll);
        let guide = scroll.contentLayoutGuide();
        let frame = scroll.frameLayoutGuide();
        let width = content.widthAnchor().constraintEqualToConstant(520.0);
        width.setPriority(750.0);
        let constraints = [
            scroll
                .topAnchor()
                .constraintEqualToAnchor(&view.topAnchor()),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor(&view.bottomAnchor()),
            scroll
                .leadingAnchor()
                .constraintEqualToAnchor(&view.leadingAnchor()),
            scroll
                .trailingAnchor()
                .constraintEqualToAnchor(&view.trailingAnchor()),
            content
                .topAnchor()
                .constraintEqualToAnchor_constant(&guide.topAnchor(), 40.0),
            content
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&guide.bottomAnchor(), -40.0),
            content
                .centerXAnchor()
                .constraintEqualToAnchor(&frame.centerXAnchor()),
            content
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&frame.widthAnchor(), -40.0),
            width,
        ];
        let refs: Vec<&NSLayoutConstraint> = constraints.iter().map(|c| &**c).collect();
        NSLayoutConstraint::activateConstraints(&NSArray::from_slice(&refs), mtm);

        UI.with(|ui| {
            *ui.borrow_mut() = Some(Ui {
                controller: vc.clone(),
                game,
                username,
                server,
                folder,
                status,
                layout,
                world,
                distance,
                distance_label,
                fps,
                gui,
                button_scale,
                button_label,
                press,
                press_label,
                haptics,
                settings,
                _target: target,
            })
        });
        refresh_folder();
        refresh_values();
        present(mtm, &vc);
    }

    /// The labels that show the sliders' values.
    fn refresh_values() {
        UI.with(|ui| {
            let ui = ui.borrow();
            let Some(ui) = ui.as_ref() else { return };
            ui.distance_label.setText(Some(&text(&format!(
                "Render distance: {} chunks",
                ui.distance.value().round() as u32
            ))));
            ui.button_label.setText(Some(&text(&format!(
                "Button size: {} %",
                ui.button_scale.value().round() as u32
            ))));
            ui.press_label.setText(Some(&text(&format!(
                "Hold to break: {} ms",
                (ui.press.value() / 10.0).round() as u32 * 10
            ))));
        });
    }

    /// What the game folder holds, and the choices that depend on it.
    fn refresh_folder() {
        UI.with(|ui| {
            let ui = ui.borrow();
            let Some(ui) = ui.as_ref() else { return };
            let docs = documents();
            let own = ui.game == docs;
            ui.folder.setText(Some(&text(&if own {
                "Horizon's own folder (Files › On My iPad › Horizon)".to_owned()
            } else {
                ui.game.display().to_string()
            })));
            let info = settings::scan(&ui.game, &docs);
            let mut lines = vec![match &info.resources {
                Some(r) if r.starts_with(&ui.game) => "✓ Game resources in this folder".to_owned(),
                Some(_) => "✓ Game resources in Horizon's own folder".to_owned(),
                None => "✗ No game resources yet: copy the prepared \u{201c}resources\u{201d} \
                         folder into Horizon's own folder or this one"
                    .to_owned(),
            }];
            lines.push(if info.saves.is_empty() {
                "• No worlds yet".to_owned()
            } else {
                format!("✓ Worlds: {}", info.saves.join(", "))
            });
            lines.push(if info.asset_objects {
                "✓ Sounds from this folder's assets".to_owned()
            } else {
                "• No assets store here: the game is silent unless the resources hold sounds"
                    .to_owned()
            });
            ui.status.setText(Some(&text(&lines.join("\n"))));
            let layout = match ui.settings.layout.as_str() {
                "" => if settings::layout_path(&ui.settings, &ui.game, &docs).is_some() {
                    "Layout: default.json"
                } else {
                    "Layout: Pojav's default"
                }
                .to_owned(),
                "-" => "Layout: Pojav's default".to_owned(),
                name => format!("Layout: {name}"),
            };
            set_title(&ui.layout, &format!("{layout} ›"));
            let world = if ui.settings.quick_world.is_empty() {
                "Start at the title screen ›".to_owned()
            } else {
                format!("Open world {} at start ›", ui.settings.quick_world)
            };
            set_title(&ui.world, &world);
        });
    }

    fn on_play(mtm: MainThreadMarker) {
        let result = UI.with(|ui| {
            let mut ui = ui.borrow_mut();
            let ui = ui.as_mut()?;
            let s = &mut ui.settings;
            s.username = ui
                .username
                .text()
                .map_or_else(String::new, |t| t.to_string());
            s.quick_server = ui.server.text().map_or_else(String::new, |t| t.to_string());
            s.render_distance = ui.distance.value().round() as u32;
            s.max_fps = FPS[(ui.fps.selectedSegmentIndex().max(0) as usize).min(3)];
            s.gui_scale = ui.gui.selectedSegmentIndex().max(0) as u32;
            s.button_scale = ui.button_scale.value().round() as u32;
            s.press_ms = (ui.press.value() / 10.0).round() as u32 * 10;
            s.haptics = ui.haptics.isOn();
            Some((s.clone(), ui.game.clone(), ui.controller.clone()))
        });
        let Some((settings, game, controller)) = result else {
            return;
        };
        match play(&settings, &game) {
            Ok(()) => controller.dismissViewControllerAnimated_completion(true, None),
            Err(e) => alert(mtm, "Can't start yet", &e),
        }
    }

    pub fn launch_failed(message: &str) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let up = UI.with(|ui| ui.borrow().as_ref().map(|u| u.controller.clone()));
        if let Some(vc) = up {
            if vc.presentingViewController().is_none() {
                present(mtm, &vc);
            }
        }
        alert(mtm, "Horizon couldn't start", message);
    }

    pub fn show_menu() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let current = std::fs::read(bookmark_file(&documents()))
            .is_ok()
            .then_some("Playing from a chosen folder.")
            .unwrap_or("Playing from Horizon's own folder (Files › On My iPad › Horizon).");
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&text("Horizon")),
            Some(&text(current)),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        a.addAction(&action(
            mtm,
            "Choose Minecraft folder…",
            UIAlertActionStyle::Default,
            move || pick(mtm, true),
        ));
        a.addAction(&action(
            mtm,
            "Use Horizon's own folder",
            UIAlertActionStyle::Default,
            move || {
                let _ = std::fs::remove_file(bookmark_file(&documents()));
                alert(mtm, "Horizon's own folder", "Used from the next start.");
            },
        ));
        a.addAction(&action(
            mtm,
            "Quit Horizon",
            UIAlertActionStyle::Destructive,
            || std::process::exit(0),
        ));
        a.addAction(&action(mtm, "Cancel", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    pub fn haptic(medium: bool) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let style = if medium {
            UIImpactFeedbackStyle::Medium
        } else {
            UIImpactFeedbackStyle::Light
        };
        // initWithStyle:forView: is iOS 17 only.
        #[allow(deprecated)]
        let g =
            UIImpactFeedbackGenerator::initWithStyle(UIImpactFeedbackGenerator::alloc(mtm), style);
        g.impactOccurred();
    }
}
