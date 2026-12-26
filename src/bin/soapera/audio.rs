//! 出声：台词、曲子、音效。
use super::*;

#[derive(Component)]
pub(super) struct Talk;
/// 背景音乐：哪个文件，这会儿多响
#[derive(Component)]
pub(super) struct Tune(std::path::PathBuf, f32);
/// 出声：台词一句一句放；曲子淡入淡出，有人说话就压低
pub(super) fn voice(
    mut g: ResMut<Game>,
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut files: ResMut<Assets<AudioSource>>,
    talks: Query<Entity, With<Talk>>,
    mut tunes: Query<(Entity, &mut Tune, Option<&mut AudioSink>)>,
    mut reel: Option<ResMut<film::Reel>>,
) {
    let now = time.elapsed_secs();
    let g = &mut *g;
    if let Some(r) = reel.as_mut().filter(|r| r.fresh) {
        r.fresh = false;
        tunes.iter().for_each(|(_, t, _)| r.play(&t.0, now, t.1, true));
    }
    let quiet = std::env::var("QUIET").is_ok(); // 自测时不出声
    if std::mem::take(&mut g.show.hush) {
        talks.iter().for_each(|e| commands.entity(e).despawn());
        if let Some(r) = &mut reel {
            r.hush(now);
        }
    }
    let mut load = |f: &std::path::Path| std::fs::read(f).ok().map(|b| files.add(AudioSource { bytes: b.into() }));
    for f in std::mem::take(&mut g.show.play) {
        let noise = f.parent().is_some_and(|d| d.ends_with("音效"));
        let loud = if noise { 0.6 } else { 1.0 };
        if let Some(h) = load(&f) {
            if let Some(r) = &mut reel {
                r.play(&f, now, loud, false);
            }
            commands.spawn((
                AudioPlayer(h),
                PlaybackSettings {
                    muted: quiet,
                    volume: bevy::audio::Volume::Linear(loud),
                    ..PlaybackSettings::DESPAWN
                },
                Talk,
            ));
        }
    }
    let want = {
        let mut w = g.core.w.lock();
        g.show.flip(&mut w);
        // 幕没拉开的时候，放引擎自带的开场曲；拉开了才归导演
        let lobby = g.show.front && (!w.ended || w.tune.is_empty());
        let want = if w.no_music {
            Err(None)
        } else if lobby {
            Err(Some(std::path::PathBuf::from(assets()).join("opening.ogg")))
        } else {
            Ok(w.tunes.get(&w.tune).cloned())
        };
        g.show.flip(&mut w);
        want
    };
    let s = &g.core.sound;
    let want = match want {
        Err(f) => f.filter(|f| f.exists()),
        Ok(d) => d
            .and_then(|d| s.tune(&d))
            .and_then(|k| if let soapera::sound::Clip::Ready(f, _) = s.get(&k) { Some(f) } else { None }),
    };
    let top = if g.show.talking() || !matches!(g.mode, Mode::Off | Mode::Play) { 0.16 } else { 0.34 };
    let mut on = false;
    for (e, mut t, sink) in &mut tunes {
        let mine = want.as_ref() == Some(&t.0);
        on |= mine;
        let to = if mine { top } else { 0.0 };
        let v = t.1 + (to - t.1).clamp(-time.delta_secs() * 0.25, time.delta_secs() * 0.2);
        if v != t.1 {
            t.1 = v;
            if let Some(r) = &mut reel {
                r.turn(&t.0, now, v);
            }
            if let Some(mut s) = sink {
                s.set_volume(bevy::audio::Volume::Linear(v));
            }
        }
        if !mine && t.1 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
    // 新曲子等旧的淡下去一半再进
    if let (Some(f), false, true) = (want, on, tunes.iter().all(|t| t.1.1 < 0.08))
        && let Some(h) = load(&f)
    {
        if let Some(r) = &mut reel {
            r.play(&f, now, 0.0, true);
        }
        commands.spawn((
            AudioPlayer(h),
            PlaybackSettings { muted: quiet, volume: bevy::audio::Volume::Linear(0.0), ..PlaybackSettings::LOOP },
            Tune(f, 0.0),
        ));
    }
}
