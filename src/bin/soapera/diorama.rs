//! 立体的台：把地图搭成有高低的一片，人和东西是立着的纸片，再打上光。
//! 镜头拍下来的是一张图，交给 `screen.rs` 贴在屏幕上，幕布、字、舞台照旧画在它上头。
use super::{
    lens::{CELL, Lens},
    look::Pic,
    *,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::{Hdr, RenderTarget},
    core_pipeline::tonemapping::Tonemapping,
    image::ImageSampler,
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    post_process::{
        bloom::Bloom,
        dof::{DepthOfField, DepthOfFieldMode},
        effect_stack::Vignette,
    },
    render::{
        render_resource::Face,
        view::{ColorGrading, ColorGradingGlobal, ColorGradingSection},
    },
};
use soapera::tools::Relief;

/// 一个点先放大几倍再给显卡，斜着看边也利索
const FINE: usize = 4;
/// 地图外头接着往外铺几格，慢慢黑下去
const APRON: i32 = 8;
/// 最多几盏跟着戏走的灯，头几盏投影子
const LIGHTS: usize = 10;
const SHADED: usize = 2;

/// 拍戏的镜头
#[derive(Component)]
pub(super) struct Eye;
/// 屏幕上放戏的那一块
#[derive(Component)]
pub(super) struct Scene3;
/// 地图搭出来的东西，换地图就整个拆掉
#[derive(Component)]
pub(super) struct Built;
#[derive(Component)]
pub(super) struct Sun;
/// 立着的一张纸片：第几张。里头那一层管大小和转
#[derive(Component)]
pub(super) struct Stand(usize);
#[derive(Component)]
pub(super) struct Sheet;
/// 贴在镜头前头的特效
#[derive(Component)]
pub(super) struct Glass;
#[derive(Component)]
pub(super) struct Bulb(usize);

#[derive(Resource)]
pub(super) struct Set {
    view: Handle<Image>,
    quad: Handle<Mesh>,
    glass: Handle<Image>,
    film: Handle<StandardMaterial>,
    stamp: u32,
    /// 影子是照多远算的
    far: f32,
    /// 纸片的料：哪张画、第几帧、染什么色
    skins: HashMap<(String, usize, [u8; 3]), Handle<StandardMaterial>>,
    rev: Option<u32>,
}

/// 放大的图，四周留一圈空；空的地方也垫上旁边的颜色，免得边上发黑
fn fine(w: usize, h: usize, px: &[u8], rim: usize) -> Image {
    let (nw, nh) = (w + rim * 2, h + rim * 2);
    let at = |x: i32, y: i32| {
        let ok = x >= 0 && y >= 0 && x < w as i32 && y < h as i32;
        ok.then(|| <[u8; 4]>::try_from(&px[(y as usize * w + x as usize) * 4..][..4]).unwrap()).filter(|c| c[3] > 0)
    };
    let mut small = Vec::with_capacity(nw * nh);
    for y in 0..nh as i32 {
        for x in 0..nw as i32 {
            let (x, y) = (x - rim as i32, y - rim as i32);
            small.push(at(x, y).unwrap_or_else(|| {
                let near = [(0, 1), (1, 0), (-1, 0), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)];
                near.iter().find_map(|d| at(x + d.0, y + d.1)).map_or([0; 4], |c| [c[0], c[1], c[2], 0])
            }));
        }
    }
    let mut out = Vec::with_capacity(nw * nh * FINE * FINE * 4);
    for y in 0..nh * FINE {
        for x in 0..nw * FINE {
            out.extend(small[y / FINE * nw + x / FINE]);
        }
    }
    let mut m = screen::picture_of(nw * FINE, nh * FINE, out);
    m.sampler = ImageSampler::linear();
    m
}

pub(super) fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let view = images.add(Image::new_target_texture(16, 16, TextureFormat::Rgba8UnormSrgb, None));
    let glass = images.add(blank(4, 4));
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    // 比白还亮一点，才泛得出光
    let film = mats.add(StandardMaterial {
        base_color: Color::linear_rgb(1.5, 1.5, 1.5),
        base_color_texture: Some(glass.clone()),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: px(0), top: px(0), ..default() },
        ImageNode { image: view.clone(), image_mode: NodeImageMode::Stretch, ..default() },
        GlobalZIndex(1),
        Visibility::Hidden,
        Scene3,
    ));
    commands
        .spawn((
            Camera3d::default(),
            Camera { order: -1, clear_color: ClearColorConfig::Custom(Color::BLACK), is_active: false, ..default() },
            RenderTarget::Image(view.clone().into()),
            Projection::Perspective(PerspectiveProjection { fov: Lens::fov(), ..default() }),
            Hdr,
            Msaa::Sample4,
            Tonemapping::TonyMcMapface,
            // 泛光会把颜色冲淡，这里补回来
            ColorGrading {
                global: ColorGradingGlobal { post_saturation: 1.08, ..default() },
                midtones: ColorGradingSection { contrast: 1.08, ..default() },
                ..default()
            },
            Bloom { intensity: 0.08, ..Bloom::NATURAL },
            DepthOfField { mode: DepthOfFieldMode::Bokeh, max_circle_of_confusion_diameter: 5.0, ..default() },
            Vignette { intensity: 0.45, radius: 0.85, smoothness: 1.2, ..default() },
            Transform::default(),
            bevy::camera::ShadowLodOrigin,
            Eye,
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(quad.clone()),
                MeshMaterial3d(film.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
                Glass,
            ));
        });
    // 太阳或者月亮：左上角斜着照下来，影子落在右后边
    commands.spawn((
        DirectionalLight { shadow_maps_enabled: true, ..default() },
        Transform::default().looking_to(Vec3::new(0.55, -1.0, -0.5), Vec3::Y),
        shade(40.0),
        Sun,
    ));
    for i in 0..LIGHTS {
        commands.spawn((
            PointLight { shadow_maps_enabled: i < SHADED, intensity: 0.0, range: 14.0, radius: 0.2, ..default() },
            Transform::default(),
            Visibility::Hidden,
            Bulb(i),
        ));
    }
    for i in 0..200 {
        commands.spawn((Transform::default(), Visibility::Hidden, Stand(i))).with_children(|p| {
            p.spawn((Mesh3d(quad.clone()), MeshMaterial3d(mats.reserve_handle()), Transform::default(), Sheet));
        });
    }
    commands.insert_resource(bevy::light::DirectionalLightShadowMap { size: 4096 });
    commands.insert_resource(Set { view, quad, glass, film, stamp: 0, far: 0.0, skins: default(), rev: None });
}

/// 影子只算镜头看得见的那一段：离镜头 far 上下
fn shade(far: f32) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        num_cascades: 2,
        minimum_distance: far * 0.6,
        first_cascade_far_bound: far * 1.02,
        maximum_distance: far * 1.5,
        ..default()
    }
    .build()
}

#[derive(Default)]
struct Shell {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    ind: Vec<u32>,
}
impl Shell {
    /// 四个角按左上、右上、右下、左下；明暗上下可以不一样
    fn quad(&mut self, p: [Vec3; 4], uv: [[f32; 2]; 4], n: Vec3, dim: [f32; 4]) {
        let at = self.pos.len() as u32;
        self.pos.extend(p.map(|v| v.to_array()));
        self.nor.extend([n.to_array(); 4]);
        self.uv.extend(uv);
        self.col.extend(dim.map(|d| [d, d, d, 1.0]));
        self.ind.extend([0, 2, 1, 0, 3, 2].map(|i| at + i));
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.ind))
    }
}
/// 把一列列高低搭成面。画面外头的几格照着边上那一格接着铺，越远越黑
fn shell(r: &Relief) -> Mesh {
    let mut s = Shell::default();
    let (w, h) = (r.size.0 as f32, r.size.1 as f32);
    let n = r.cols.len() as i32;
    let away = |x: f32, y: f32| {
        let d = (-x).max(x - w).max(0.0).hypot((-y).max(y - h).max(0.0));
        (1.0 - d / (APRON as f32 * CELL)).clamp(0.0, 1.0).powi(2)
    };
    // 图上哪一点的颜色；出了边就折回来
    let fold = |v: f32, m: f32| {
        let v = v.rem_euclid(m * 2.0);
        if v > m { 2.0 * m - v } else { v }.clamp(0.02, m - 0.02)
    };
    for i in -APRON..n + APRON {
        let col = &r.cols[i.clamp(0, n - 1) as usize];
        let (x0, x1) = (i as f32 * CELL, i as f32 * CELL + CELL);
        // 出了左右两边，就一直用边上那一格，左右翻着接
        let (mut u0, mut u1) = (x0, x1);
        if i < 0 || i >= n {
            let edge = if i < 0 { 0.0 } else { w - CELL };
            let odd = (if i < 0 { -i } else { i - n + 1 }) % 2 == 1;
            (u0, u1) = if odd { (edge + CELL, edge) } else { (edge, edge + CELL) };
        }
        let (u0, u1) = (fold(u0, w) / w, fold(u1, w) / w);
        // 图上 y0 到 y1，两头高 h0、h1；颜色取图上 v0 到 v1
        let lay = |s: &mut Shell, y: [f32; 2], high: [f32; 2], v: [f32; 2], n: Vec3, k: f32| {
            let v = v.map(|v| fold(v, h) / h);
            s.quad(
                [
                    Lens::spot(x0, y[0], high[0]),
                    Lens::spot(x1, y[0], high[0]),
                    Lens::spot(x1, y[1], high[1]),
                    Lens::spot(x0, y[1], high[1]),
                ],
                [[u0, v[0]], [u1, v[0]], [u1, v[1]], [u0, v[1]]],
                n,
                [away(x0, y[0]) * k, away(x1, y[0]) * k, away(x1, y[1]) * k, away(x0, y[1]) * k],
            );
        };
        for (j, a) in col.iter().enumerate() {
            let n = if a.sheer() { Vec3::Z } else { Vec3::Y };
            lay(&mut s, [a.top, a.foot], a.high, [a.top, a.foot], n, 1.0);
            let Some(b) = col.get(j + 1) else { continue };
            let (up, down) = (a.high[1], b.high[0]);
            if down > up {
                // 南边高：北边的地接着铺到墙背后，镜头低头时不露馅
                lay(&mut s, [a.foot, a.foot + down - up], [up; 2], [a.foot, a.foot - (down - up)], Vec3::Y, 0.7);
            } else if up > down {
                // 北边高又没画正面：补一道
                let t = up - down;
                lay(&mut s, [a.foot, a.foot + t], [up, down], [a.foot, a.foot - t.min(CELL)], Vec3::Z, 0.75);
            }
        }
        // 上下两头接着铺
        let (first, last) = (col[0], col[col.len() - 1]);
        for k in 0..APRON {
            let t = k as f32 * CELL;
            let row = |y: f32| [y, y + CELL];
            lay(&mut s, row(h + t), [last.high[1]; 2], [h - t, h - t - CELL], Vec3::Y, 1.0);
            let (y, base) = (row(-t - CELL), first.high[0]);
            if r.sky {
                // 天接着往上长
                lay(&mut s, y, [base + t + CELL, base + t], [0.0, 1.0], Vec3::Z, 1.0);
            } else {
                lay(&mut s, y, [base; 2], [t + CELL, t], Vec3::Y, 1.0);
            }
        }
        // 比旁边高出来的，补上侧面
        for (d, x, u) in [(-1, x0, u0), (1, x1, u1)] {
            let Some(side) = (0..n).contains(&i).then(|| r.cols.get((i + d) as usize)).flatten() else { continue };
            for a in col.iter().filter(|a| !a.sheer()) {
                let mid = (a.top + a.foot) / 2.0;
                let low = side.iter().find(|b| mid < b.foot).map_or(a.high[0], |b| b.high[0].min(b.high[1]));
                if low >= a.high[0] - 0.5 {
                    continue;
                }
                let (y0, y1) = (a.top + a.high[0], a.foot + a.high[0]);
                let drop = a.high[0] - low;
                let p = |y: f32, h: f32| Lens::spot(x, y - h, h);
                let mut c = [p(y0, a.high[0]), p(y1, a.high[0]), p(y1, low), p(y0, low)];
                let (v0, v1) = (fold(a.top, h) / h, fold(a.foot, h) / h);
                let du = drop.min(12.0) / w * if d < 0 { 1.0 } else { -1.0 };
                let mut uv = [[u, v0], [u, v1], [u + du, v1], [u + du, v0]];
                if d > 0 {
                    (c, uv) = ([c[1], c[0], c[3], c[2]], [uv[1], uv[0], uv[3], uv[2]]);
                }
                s.quad(c, uv, Vec3::X * d as f32, [0.8, 0.8, 0.55, 0.55]);
            }
        }
    }
    s.mesh()
}

fn lamp(color: [u8; 3], power: f32) -> PointLight {
    PointLight { color: rgb(color), intensity: 200_000.0 * power, range: 16.0, radius: 0.2, ..default() }
}

/// 换了地图：拆了重搭
pub(super) fn build(
    mut commands: Commands,
    g: Res<Game>,
    mut set: ResMut<Set>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<Built>>,
    mut sun: Single<&mut DirectionalLight, With<Sun>>,
    mut all: ResMut<bevy::light::GlobalAmbientLight>,
) {
    let Some((_, _, r)) = g.show.relief.as_ref().filter(|_| g.show.stamp != set.stamp) else { return };
    set.stamp = g.show.stamp;
    old.iter().for_each(|e| commands.entity(e).despawn());
    let paper = |images: &mut Assets<Image>, w, h, px: &[u8], rim| images.add(fine(w, h, px, rim));
    let ground = StandardMaterial {
        base_color_texture: Some(paper(&mut images, r.size.0, r.size.1, &r.px, 0)),
        emissive: if r.glow.is_empty() { LinearRgba::BLACK } else { LinearRgba::rgb(0.7, 0.7, 0.7) },
        emissive_texture: (!r.glow.is_empty()).then(|| paper(&mut images, r.size.0, r.size.1, &r.glow, 0)),
        perceptual_roughness: 0.95,
        reflectance: 0.15,
        cull_mode: Some(Face::Back),
        ..default()
    };
    commands.spawn((Mesh3d(meshes.add(shell(r))), MeshMaterial3d(mats.add(ground)), Built));
    for c in &r.cards {
        let img = paper(&mut images, c.w, c.h, &c.px, 1);
        let at = Lens::stand(r, c.x + c.w as f32 / 2.0, c.base - c.h as f32 / 2.0, c.base);
        commands.spawn((
            Mesh3d(set.quad.clone()),
            MeshMaterial3d(mats.add(cloth(img))),
            Transform::from_translation(at + Vec3::Z * 0.01).with_scale(Vec3::new(
                (c.w + 2) as f32 / CELL,
                (c.h + 2) as f32 / CELL * Lens::tall(),
                1.0,
            )),
            Built,
        ));
    }
    for l in &r.lamps {
        let at = Lens::stand(r, l.x, l.base - l.up, l.base);
        // 挂得高的灯要更亮，才照得到地上
        let power = if r.glow.is_empty() { (l.up / 14.0).powi(2).clamp(0.5, 2.5) } else { 0.25 };
        commands.spawn((lamp(l.color, power), Transform::from_translation(at + Vec3::Z * 0.4), Built));
    }
    // 画得暗的地图是夜里、洞里：冷光、暗一点，让火光显出来；画得亮的是白天
    let day = ((r.light - 0.2) / 0.2).clamp(0.0, 1.0);
    let mix = |a: f32, b: f32| a + (b - a) * day;
    sun.color = Color::linear_rgb(mix(0.62, 1.0), mix(0.74, 0.93), mix(1.0, 0.8));
    sun.illuminance = mix(2600.0, 4200.0);
    all.color = Color::linear_rgb(mix(0.72, 0.86), mix(0.84, 0.93), 1.0);
    all.brightness = mix(1050.0, 850.0);
}
/// 纸片：两面都看得见，边上利索，背着光也透一点
fn cloth(img: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(img),
        alpha_mode: AlphaMode::AlphaToCoverage,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        diffuse_transmission: 0.3,
        cull_mode: None,
        ..default()
    }
}

/// 每一帧：镜头、灯、站着的人
pub(super) fn stage(
    mut commands: Commands,
    mut g: ResMut<Game>,
    mut set: ResMut<Set>,
    win: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut eye: Single<(&mut Camera, &mut Transform, &mut DepthOfField), With<Eye>>,
    mut pane: Single<(&mut Node, &mut Visibility), (With<Scene3>, Without<Stand>, Without<Glass>, Without<Bulb>)>,
    mut glass: Single<(&mut Transform, &mut Visibility), (With<Glass>, Without<Eye>, Without<Stand>)>,
    mut bulbs: Query<
        (&Bulb, &mut PointLight, &mut Transform, &mut Visibility),
        (Without<Eye>, Without<Glass>, Without<Stand>),
    >,
    mut stands: Query<(&Stand, &mut Transform, &mut Visibility, &Children), (Without<Eye>, Without<Glass>)>,
    mut sheets: Query<
        (&mut Transform, &mut MeshMaterial3d<StandardMaterial>),
        (With<Sheet>, Without<Stand>, Without<Eye>, Without<Glass>, Without<Bulb>),
    >,
    kids: Query<Entity, With<Sheet>>,
    mut sun: Single<&mut CascadeShadowConfig, With<Sun>>,
) {
    let g = &mut *g;
    let on = g.show.open > 0.0 && g.show.relief.is_some();
    see(&mut pane.1, on);
    if eye.0.is_active != on {
        eye.0.is_active = on;
    }
    if !on {
        return;
    }
    let r = g.show.relief.as_ref().unwrap().2.clone();
    let lens = g.show.lens;
    // 画面多大就拍多大，一个真实的点都不糊
    let sf = win.scale_factor();
    let (w, h) = (lens.room.0 * g.show.z, lens.room.1 * g.show.z);
    let size = UVec2::new((w * sf).round().max(16.0) as u32, (h * sf).round().max(16.0) as u32);
    if images.get(&set.view).is_some_and(|i| i.size() != size)
        && let Some(mut i) = images.get_mut(&set.view)
    {
        i.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
    }
    if pane.0.width != px(w) || pane.0.height != px(h) {
        (pane.0.width, pane.0.height) = (px(w), px(h));
    }
    let (at, to) = lens.eye();
    *eye.1 = Transform::from_translation(at).looking_at(to, Vec3::Y);
    // 只有最远最近的两头稍微虚一点。拉得多远都虚成一个样
    let focus = lens.focus(g.show.sharp);
    if (focus - set.far).abs() > 0.5 {
        set.far = focus;
        **sun = shade(focus);
    }
    (eye.2.focal_distance, eye.2.max_depth) = (focus, focus * 2.5);
    eye.2.aperture_f_stops = 0.75 * 86.0 / focus;

    see(&mut glass.1, g.show.glow.is_some());
    if let Some(c) = g.show.glow.take() {
        // 贴着镜头，左上角对齐
        let near = 0.5;
        let k = near * 2.0 * (Lens::fov() / 2.0).tan() / lens.room.1;
        let (cw, ch) = (c.w as f32, c.h as f32);
        let mid = Vec3::new((cw - lens.room.0) / 2.0 * k, (lens.room.1 - ch) / 2.0 * k, -near);
        *glass.0 = Transform::from_translation(mid).with_scale(Vec3::new(cw * k, ch * k, 1.0));
        if let Some(mut img) = images.get_mut(&set.glass) {
            if img.width() != c.w as u32 || img.height() != c.h as u32 {
                *img = blank(c.w as u32, c.h as u32);
            }
            img.data = Some(c.px);
        }
        // 图换了，料也得跟着重新绑一遍
        if let Some(mut m) = mats.get_mut(&set.film) {
            m.base_color_texture = Some(set.glass.clone());
        }
    }
    for (b, mut l, mut t, mut v) in &mut bulbs {
        let Some(x) = g.show.lights.get(b.0) else {
            see(&mut v, false);
            continue;
        };
        see(&mut v, true);
        let new = lamp(x.color, x.power);
        (l.color, l.intensity) = (new.color, new.intensity);
        *t = Transform::from_translation(Lens::stand(&r, x.x, x.base - x.up - 8.0, x.base) + Vec3::Z * 0.6);
    }

    if set.rev != g.rev {
        set.skins.clear();
        set.rev = g.rev;
    }
    for (s, mut t, mut v, kid) in &mut stands {
        let Some((p, skins)) = g.show.pics.get(s.0).and_then(|p| Some((p, g.art.get(&p.key)?))) else {
            see(&mut v, false);
            continue;
        };
        see(&mut v, true);
        let frame = p.frame % skins.len();
        let skin = &skins[frame];
        let own = set.skins.entry((p.key.clone(), frame, p.tint)).or_insert_with(|| {
            let img = images.add(fine(skin.w, skin.h, &skin.px, 1));
            mats.add(match p.key.as_str() {
                "·影" => StandardMaterial {
                    base_color: Color::BLACK.with_alpha(0.45),
                    base_color_texture: Some(img),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                },
                // 闪光、火花自己会亮
                k if k.starts_with('·') => StandardMaterial {
                    base_color: (rgb(p.tint).to_linear() * 2.5).with_alpha(1.0).into(),
                    base_color_texture: Some(img),
                    unlit: true,
                    alpha_mode: AlphaMode::AlphaToCoverage,
                    cull_mode: None,
                    ..default()
                },
                _ => cloth(img),
            })
        });
        let Ok((mut kt, mut km)) = sheets.get_mut(kid[0]) else { continue };
        if km.0 != *own {
            km.0 = own.clone();
            let casts = !p.key.starts_with('·');
            if let Ok(mut e) = kids.get(kid[0]).map(|e| commands.entity(e)) {
                if casts {
                    e.remove::<NotShadowCaster>();
                } else {
                    e.insert(NotShadowCaster);
                }
            }
        }
        (*t, *kt) = place(&r, p, skin.w as f32, skin.h as f32, s.0);
    }
}
/// 一张纸片摆在哪儿。外头那层管位置和拉高，里头那层管大小、翻面和转
fn place(r: &Relief, p: &Pic, w: f32, h: f32, order: usize) -> (Transform, Transform) {
    let (x, y) = (p.x + w / 2.0, p.y + h / 2.0);
    let size = Vec3::new((w + 2.0) / CELL * if p.flip { -1.0 } else { 1.0 }, (h + 2.0) / CELL, 1.0);
    if p.key == "·影" {
        // 平铺在脚底下
        let at = Lens::spot(x, y, r.lift(x, p.base - 1.0)) + Vec3::Y * 0.02;
        let down = Transform::from_translation(at).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
        return (down, Transform::from_scale(size * Vec3::new(1.0, 1.5, 1.0)));
    }
    // 站在同一处的，后画的往前挪一丝，免得两张叠着打架
    let at = Lens::stand(r, x, y, p.base) + Vec3::Z * (0.02 + order as f32 * 0.002);
    (
        Transform::from_translation(at).with_scale(Vec3::new(1.0, Lens::tall(), 1.0)),
        Transform::from_rotation(Quat::from_rotation_z(-p.spin.to_radians())).with_scale(size),
    )
}
