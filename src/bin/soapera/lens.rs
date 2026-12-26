//! 镜头：斜着从南边往下看。地图上的一点，在立体的台上是哪儿、落在画面的哪儿，都在这儿算。
//! 纵深拉长、高处拉高，刚好抵消斜着看的压扁，所以对焦的那一行，一个点还是一个点，像素画不走样。
use bevy::prelude::Vec3;
use soapera::tools::Relief;

/// 往下斜多少度。越小越像平视，墙越高、远近越明显
const PITCH: f32 = 40.0;
/// 镜头多广。越大近大远小越厉害；大了人一走动，满屏的东西都跟着歪，看着晕
const FOV: f32 = 7.0;
/// 立体的台上，一格地是一
pub const CELL: f32 = 16.0;

#[derive(Clone, Copy, Default)]
pub struct Lens {
    /// 画面正中对着地图的哪一点
    pub mid: (f32, f32),
    /// 画面看得见几个点宽、几个点高
    pub room: (f32, f32),
}
fn tilt() -> (f32, f32) {
    PITCH.to_radians().sin_cos()
}
impl Lens {
    pub fn new(mid: (f32, f32), room: (f32, f32)) -> Self {
        Lens { mid, room }
    }
    pub fn fov() -> f32 {
        FOV.to_radians()
    }
    /// 镜头离正中那一点多远，按点算
    pub fn far(&self) -> f32 {
        self.room.1 / 2.0 / (FOV.to_radians() / 2.0).tan()
    }
    /// 正中往上、往下各看得见几个点的地。最上头那一行要是垫高了 high，离镜头近，看得见的就少
    pub fn reach(&self, high: f32) -> (f32, f32) {
        let ((s, c), d, h) = (tilt(), self.far(), self.room.1 / 2.0);
        let lean = h * c / s;
        (h * (d - high * (s / c + c / s)) / (d - lean), h * d / (d + lean))
    }
    /// 左右各看得见几个点。照最底下那一行算，哪一行都用这个数：人贴着边上下走，镜头不能跟着左右晃
    pub fn side(&self) -> f32 {
        let (s, c) = tilt();
        self.room.0 / 2.0 / (1.0 + self.room.1 / 2.0 * c / s / self.far())
    }
    /// 画面左上角大概在地图的哪儿
    pub fn corner(&self) -> (f32, f32) {
        (self.mid.0 - self.room.0 / 2.0, self.mid.1 - self.room.1 / 2.0)
    }
    /// 立在 base 那一行上的东西，画在图上 (x, y) 的那一点：落在画面哪儿，近大远小几倍
    pub fn see(&self, r: &Relief, x: f32, y: f32, base: f32) -> (f32, f32, f32) {
        let ((s, c), d) = (tilt(), self.far());
        let row = base + r.lift(x, base - 1.0);
        let deep = d - (row - y) * s / c - (row - self.mid.1) * c / s;
        let k = d / deep.max(d * 0.2);
        ((x - self.mid.0) * k + self.room.0 / 2.0, (y - self.mid.1) * k + self.room.1 / 2.0, k)
    }
    /// 图上 (x, y) 那一点，高出地面 high：在立体的台上是哪儿
    pub fn spot(x: f32, y: f32, high: f32) -> Vec3 {
        let (s, c) = tilt();
        Vec3::new(x, high / c, (y + high) / s) / CELL
    }
    /// 立在 base 那一行上的东西，图上 (x, y) 的那一点
    pub fn stand(r: &Relief, x: f32, y: f32, base: f32) -> Vec3 {
        Lens::spot(x, y, r.lift(x, base - 1.0) + base - y)
    }
    /// 竖着的一个点，在台上有多高
    pub fn tall() -> f32 {
        1.0 / tilt().1
    }
    /// 镜头摆在哪儿，对着哪儿
    pub fn eye(&self) -> (Vec3, Vec3) {
        let ((s, c), at) = (tilt(), Lens::spot(self.mid.0, self.mid.1, 0.0));
        (at + Vec3::new(0.0, s, c) * self.far() / CELL, at)
    }
    /// 那一行离镜头多远，对焦用
    pub fn focus(&self, row: f32) -> f32 {
        let (s, c) = tilt();
        (self.far() - (row - self.mid.1) * c / s) / CELL
    }
}
