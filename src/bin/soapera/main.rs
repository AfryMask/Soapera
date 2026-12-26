//! 窗口：上面是戏，底下是舞台，导演站在舞台左边，输入框在舞台中间。屏幕上别的一概没有，要摆什么由导演定。
mod audio;
mod film;
mod input;
mod look;
mod panels;
mod screen;
mod selftest;
use bevy::{
    asset::RenderAssetUsages,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        view::screenshot::{Screenshot, save_to_disk},
    },
    text::{EditableText, TextCursorStyle, TextEdit},
    ui::RelativeCursorPosition,
    ui_widgets::TextInput,
    winit::{UpdateMode, WinitSettings},
};
use look::*;
use panels::Row_;
use screen::see;
use soapera::{agents, art::Canvas, saves, stage::Core, world::World as Book};
use std::{collections::HashMap, sync::Arc, time::Duration};

fn rgb(c: [u8; 3]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}
const INK: [u8; 3] = [24, 16, 20];
const PANEL: [u8; 3] = [36, 24, 28];
const LINE: [u8; 3] = [104, 72, 52];
const TEXT: [u8; 3] = [236, 222, 194];
const DIM: [u8; 3] = [164, 142, 116];
const GOLD: [u8; 3] = [230, 184, 96];
const RED: [u8; 3] = [214, 96, 80];
const PAPER: [u8; 3] = [248, 238, 214];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Off,
    Play,
    Say,
    Do,
    Talk,
}
#[derive(Clone, PartialEq, Debug)]
enum Act {
    Director,
    /// 开始录、存好
    Film,
    /// 打开一个网址
    Link(&'static str),
    Does(String),
}
#[derive(Component)]
struct Hit(Act);
#[derive(Component)]
struct Screen;
/// 地图和人都挂在它底下，镜头一动只挪它
#[derive(Component)]
struct Ground;
/// 一张画。true 是站在舞台上的演员
#[derive(Component)]
struct Pict(bool, usize);
/// 特效那张画布
#[derive(Component)]
struct Glow;
#[derive(Component)]
struct Slot(usize);
/// 气泡里的字；true 是第一行的名字
#[derive(Component)]
struct SlotText(usize, bool);
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Left,
    Right,
    Bar,
    BarName,
    Ghost,
    Past,
    PastRows,
    Jobs,
    JobsText,
    Keys,
    Card,
    Director,
    Credit,
    Rec,
}
#[derive(Component)]
struct Typing;

#[derive(Resource)]
struct Game {
    core: Arc<Core>,
    show: Show,
    mode: Mode,
    /// 打开输入框以后过两帧再给光标，免得把按的那个键也打进去
    wait: u8,
    pinyin: f64,
    rows: [Vec<Row_>; 2],
    /// 对话记录：往回翻了几条；现在摆着的是哪几条
    back: usize,
    shown: (usize, usize),
    /// 右下角的按键图
    caps: Vec<(String, String)>,
    icons: HashMap<(String, u32), Handle<Image>>,
    /// 画好的图：哪张、第几帧，多宽多高
    art: HashMap<String, Vec<(Handle<Image>, f32, f32)>>,
    rev: Option<u32>,
    held: ([i32; 2], f64),
    /// 幕拉开多久了，开头一小会儿提示按键
    since: f32,
    picture: Handle<Image>,
    glow: Handle<Image>,
    face: Handle<Font>,
    live: bool,
}

fn main() {
    let live = std::env::var("OFFLINE").is_err();
    // 录像就开大窗口，高清屏上录出来正好 4K
    let film = std::env::var("REC").is_ok();
    let size = std::env::var("SIZE").unwrap_or(if film { "1920x1080" } else { "1280x800" }.into());
    let size: Vec<u32> = size.split('x').filter_map(|n| n.parse().ok()).collect();
    let mut app = App::new();
    let base = DefaultPlugins
        .set(ImagePlugin::default_nearest())
        .set(AssetPlugin { file_path: assets(), ..default() })
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "草台班子".into(),
                resolution: if film && hide() {
                    bevy::window::WindowResolution::new(size[0] * 2, size[1] * 2).with_scale_factor_override(2.0)
                } else {
                    (size[0], size[1]).into()
                },
                ..default()
            }),
            ..default()
        });
    // HIDE=1：自测时不开窗口，画到一张图上，不打扰人
    if hide() {
        app.add_plugins(base.disable::<bevy::winit::WinitPlugin>())
            .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)));
    } else {
        app.add_plugins(base);
    }
    app.insert_resource(ClearColor(rgb(INK)))
        .insert_resource(Live(live))
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::Continuous,
            unfocused_mode: if std::env::var("FRAMES").is_ok() {
                UpdateMode::Continuous
            } else {
                UpdateMode::reactive_low_power(Duration::from_millis(33))
            },
        })
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                input::keys,
                input::clicks,
                input::logic,
                screen::picture,
                screen::words,
                panels::panels,
                panels::history,
                panels::guide,
                film::button,
                audio::voice,
                film::shoot,
                selftest::shots,
            )
                .chain(),
        )
        .run();
}
fn hide() -> bool {
    std::env::var("HIDE").is_ok()
}
#[derive(Resource)]
struct Live(bool);
/// 不开窗口时画到这张图上
#[derive(Resource)]
struct Film(bevy::camera::RenderTarget);
/// 包成程序以后字体在包里，平时在项目里
fn assets() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.parent()?.join("Resources/assets")))
        .filter(|p| p.exists())
        .map(|p| p.display().to_string())
        .unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into())
}

fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    live: Res<Live>,
    win: Single<&Window>,
) {
    let mut eye = commands.spawn(Camera2d);
    if hide() {
        let (w, h) = (win.physical_width(), win.physical_height());
        let film = images.add(Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None));
        let film = bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: film,
            scale_factor: win.scale_factor(),
        });
        eye.insert((film.clone(), IsDefaultUiCamera));
        commands.insert_resource(Film(film));
    }
    commands.insert_resource(film::Booth::new());
    let face: Handle<Font> = server.load("fusion-pixel-12px.ttf");
    let picture = images.add(blank(4, 4));
    let glow = images.add(blank(4, 4));
    let font = |s: f32| TextFont { font: face.clone().into(), font_size: FontSize::Px(s), ..default() };
    let abs = || Node { position_type: PositionType::Absolute, ..default() };
    commands.spawn((
        Node { left: px(0), top: px(0), width: px(4), height: px(4), ..abs() },
        ImageNode { image: picture.clone(), image_mode: NodeImageMode::Stretch, ..default() },
        Screen,
        GlobalZIndex(5),
    ));
    commands
        .spawn((
            Node {
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                overflow: Overflow::clip(),
                ..abs()
            },
            GlobalZIndex(1),
        ))
        .with_children(|p| {
            p.spawn((Node { width: px(0), height: px(0), ..abs() }, Ground)).with_children(|p| {
                p.spawn((
                    abs(),
                    ImageNode { image: glow.clone(), image_mode: NodeImageMode::Stretch, ..default() },
                    ZIndex(300),
                    Visibility::Hidden,
                    Glow,
                ));
                for i in 0..200 {
                    p.spawn((
                        abs(),
                        ImageNode { image_mode: NodeImageMode::Stretch, ..default() },
                        ZIndex(i),
                        Visibility::Hidden,
                        Pict(false, i as usize),
                    ));
                }
            });
        });
    for i in 0..40 {
        commands.spawn((
            abs(),
            ImageNode { image_mode: NodeImageMode::Stretch, ..default() },
            GlobalZIndex(6),
            Visibility::Hidden,
            Pict(true, i),
        ));
    }
    for i in 0..60 {
        commands.spawn((abs(), GlobalZIndex(19), Visibility::Hidden, Slot(i))).with_children(|p| {
            p.spawn((
                Node {
                    padding: UiRect::axes(px(12), px(7)),
                    border: px(3).all(),
                    max_width: px(WIDE),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                BackgroundColor(rgb(PAPER)),
                BorderColor::from(rgb(INK)),
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(""),
                    font(FONT),
                    TextColor(rgb(INK)),
                    SlotText(i, true),
                    Node { display: Display::None, ..default() },
                ));
                p.spawn((Text::new(""), font(FONT), TextColor(rgb(INK)), SlotText(i, false)));
            });
        });
    }
    // 剧组进展
    commands
        .spawn((
            Node {
                padding: UiRect::axes(px(16), px(12)),
                border: px(3).all(),
                flex_direction: FlexDirection::Column,
                ..abs()
            },
            BackgroundColor(rgb(PANEL).with_alpha(0.92)),
            BorderColor::from(rgb(LINE)),
            GlobalZIndex(9),
            Visibility::Hidden,
            Part::Jobs,
        ))
        .with_children(|p| {
            p.spawn((Text::new(""), font(FONT), TextColor(rgb(TEXT)), Part::JobsText));
            // 曲子模型的许可要求：用它写曲子，界面上要看得见它的名字，点了能去它的网站
            p.spawn((
                Text::new(""),
                font(FONT),
                TextColor(rgb(TEXT)),
                RelativeCursorPosition::default(),
                Hit(Act::Link("https://acemusic.ai")),
                Part::Credit,
            ));
        });
    // 对话记录：从右边拉出来
    commands
        .spawn((
            Node {
                top: px(0),
                right: px(0),
                width: px(DRAWER),
                flex_direction: FlexDirection::Column,
                padding: px(16).all(),
                row_gap: px(10),
                border: UiRect::left(px(3)),
                overflow: Overflow::clip(),
                ..abs()
            },
            BackgroundColor(rgb(INK)),
            BorderColor::from(rgb(LINE)),
            GlobalZIndex(22),
            Visibility::Hidden,
            Part::Past,
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("对话记录　滚轮往回翻"),
                font(FONT),
                TextColor(rgb(DIM)),
                Node { flex_shrink: 0.0, ..default() },
            ));
            p.spawn((
                Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexEnd,
                    row_gap: px(10),
                    overflow: Overflow::clip(),
                    ..default()
                },
                Part::PastRows,
            ));
        });
    // 戏名
    commands
        .spawn((
            Node { justify_content: JustifyContent::Center, top: percent(26), ..abs() },
            GlobalZIndex(21),
            Visibility::Hidden,
        ))
        .insert(Part::Card)
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                font(54.0),
                TextColor(rgb(GOLD)),
                TextShadow { offset: Vec2::splat(4.0), color: rgb(INK) },
            ));
        });
    commands.spawn((
        Node { width: px(90), height: px(120), left: px(20), top: px(20), ..abs() },
        GlobalZIndex(12),
        RelativeCursorPosition::default(),
        Hit(Act::Director),
        Visibility::Hidden,
        Part::Director,
    ));
    // 右下角：按什么做什么
    commands.spawn((
        Node { right: px(120), align_items: AlignItems::Center, column_gap: px(20), ..abs() },
        GlobalZIndex(19),
        Visibility::Hidden,
        Part::Keys,
    ));
    commands.spawn((
        Node { right: px(18), ..abs() },
        Text::new(""),
        font(FONT),
        TextColor(rgb(PAPER)),
        TextShadow { offset: Vec2::splat(2.0), color: rgb(INK) },
        GlobalZIndex(31),
        RelativeCursorPosition::default(),
        Hit(Act::Film),
        Visibility::Hidden,
        Part::Rec,
    ));
    // 输入框
    commands
        .spawn((
            Node {
                min_height: px(52),
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(14), px(12)),
                column_gap: px(10),
                border: px(3).all(),
                ..abs()
            },
            BackgroundColor(rgb(PANEL)),
            BorderColor::from(rgb(GOLD)),
            GlobalZIndex(30),
            Visibility::Hidden,
            Part::Bar,
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                font(FONT),
                TextColor(rgb(GOLD)),
                Part::BarName,
                Node { flex_shrink: 0.0, ..default() },
            ));
            p.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|p| {
                p.spawn((
                    Text::new(""),
                    font(FONT),
                    TextColor(rgb(DIM)),
                    Node { left: px(2), top: px(1), ..abs() },
                    Part::Ghost,
                ));
                p.spawn((
                    Node { width: percent(100), ..default() },
                    TextInput,
                    EditableText { allow_newlines: false, max_characters: Some(300), ..default() },
                    font(FONT),
                    TextColor(rgb(TEXT)),
                    TextCursorStyle { color: rgb(GOLD), ..default() },
                    Typing,
                ));
            });
        });
    // 导演要摆的面板，空着就什么都没有
    for (part, side) in [(Part::Left, (px(16), auto())), (Part::Right, (auto(), px(16)))] {
        commands.spawn((
            Node {
                top: px(16),
                left: side.0,
                right: side.1,
                max_width: px(300),
                min_width: px(180),
                padding: px(14).all(),
                row_gap: px(9),
                flex_direction: FlexDirection::Column,
                border: px(3).all(),
                ..abs()
            },
            BackgroundColor(rgb(INK).with_alpha(0.86)),
            BorderColor::from(rgb(LINE)),
            GlobalZIndex(18),
            Visibility::Hidden,
            part,
        ));
    }
    // 自测时直接翻开一份存下的戏
    let (w, file) = match std::env::var("LOAD") {
        Ok(f) => (saves::read(f).unwrap_or_else(|e| panic!("{e}")), None),
        _ => (Book::default(), Some(saves::fresh())),
    };
    let core = Core::start(w, live.0, file.filter(|_| live.0)).expect("起不来");
    commands.insert_resource(Game {
        show: Show::with(core.sound.clone()),
        core,
        mode: Mode::Off,
        wait: 0,
        pinyin: -1.0,
        rows: default(),
        back: 0,
        shown: (0, 0),
        caps: default(),
        icons: default(),
        art: default(),
        rev: None,
        held: ([0, 0], 0.0),
        since: 0.0,
        picture,
        glow,
        face,
        live: live.0,
    });
}
fn blank(w: u32, h: u32) -> Image {
    Image::new(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; (w * h * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

impl Game {
    fn mode(&mut self, m: Mode) {
        if self.mode != m {
            self.core.hold(m == Mode::Talk, matches!(m, Mode::Say | Mode::Do));
            (self.mode, self.wait) = (m, 2);
        }
    }
    fn send(&mut self, t: &str) {
        match self.mode {
            Mode::Say => self.core.player("说", t),
            Mode::Do => self.core.player("做", t),
            Mode::Talk | Mode::Play => self.core.player("导演", t),
            Mode::Off => {}
        }
    }
}

/// 不管怎么关的（点叉、Cmd+Q、收工），都存好戏、送走剧组
impl Drop for Game {
    fn drop(&mut self) {
        self.core.save(&self.core.w.lock());
        self.core.quit();
        agents::close_all(true);
    }
}
