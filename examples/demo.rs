//! Natočí ukázkové video: skutečné UI se vykresluje mimo obrazovku, vstupy
//! se posílají přímo oknu a snímky se předávají programu FFmpeg.
//!
//! cargo run --release --example demo -- <cesta k ffmpeg> <výstup.mp4>

use std::cell::Cell;
use std::error::Error;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use listecky::{App, Note, create_app};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, Rgb8Pixel, SharedString};

const FPS: u32 = 30;
const SCALE: f32 = 1.5;
const WIDTH: u32 = 1500;
const HEIGHT: u32 = 1020;

struct Offscreen {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

struct Demo {
    app: App,
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    pixels: Vec<Rgb8Pixel>,
    mouse: (f32, f32),
    ffmpeg: Child,
}

type Res = Result<(), Box<dyn Error>>;

impl Demo {
    fn frame(&mut self) -> Res {
        self.clock
            .set(self.clock.get() + Duration::from_secs(1) / FPS);
        slint::platform::update_timers_and_animations();
        self.window.draw_if_needed(|renderer| {
            renderer.render(&mut self.pixels, WIDTH as usize);
        });
        let mut image = self.pixels.clone();
        draw_cursor(&mut image, self.mouse);
        let bytes: Vec<u8> = image.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        self.ffmpeg.stdin.as_mut().unwrap().write_all(&bytes)?;
        Ok(())
    }

    fn wait(&mut self, seconds: f32) -> Res {
        for _ in 0..(seconds * FPS as f32) as u32 {
            self.frame()?;
        }
        Ok(())
    }

    fn position(&self) -> LogicalPosition {
        LogicalPosition::new(self.mouse.0, self.mouse.1)
    }

    fn move_to(&mut self, x: f32, y: f32) -> Res {
        let from = self.mouse;
        let steps = 20;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let eased = t * t * (3.0 - 2.0 * t);
            self.mouse = (from.0 + (x - from.0) * eased, from.1 + (y - from.1) * eased);
            let position = self.position();
            self.window
                .dispatch_event(WindowEvent::PointerMoved { position });
            self.frame()?;
        }
        Ok(())
    }

    fn press(&mut self) -> Res {
        let (position, button) = (self.position(), PointerEventButton::Left);
        self.window
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        self.wait(0.07)
    }

    fn release(&mut self) -> Res {
        let (position, button) = (self.position(), PointerEventButton::Left);
        self.window
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        self.wait(0.07)
    }

    fn click(&mut self, x: f32, y: f32) -> Res {
        self.move_to(x, y)?;
        self.press()?;
        self.release()?;
        self.wait(0.4)
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) -> Res {
        self.move_to(from.0, from.1)?;
        self.press()?;
        self.move_to(to.0, to.1)?;
        self.release()?;
        self.wait(0.4)
    }

    fn key(&mut self, text: impl Into<SharedString>) {
        let text = text.into();
        self.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.window
            .dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn type_text(&mut self, text: &str) -> Res {
        for c in text.chars() {
            self.key(if c == '\n' {
                Key::Return.into()
            } else {
                SharedString::from(c)
            });
            self.wait(0.07)?;
        }
        self.wait(0.4)
    }

    fn note(&self, index: usize) -> Note {
        self.app
            .get_notes()
            .row_data(index)
            .expect("lísteček neexistuje")
    }

    /// Bod v okně podle pozice uvnitř lístečku; nástěnka začíná pod lištou.
    fn at(&self, index: usize, dx: f32, dy: f32) -> (f32, f32) {
        let note = self.note(index);
        (note.x + dx, note.y + 56.0 + dy)
    }
}

/// Šipka kurzoru: bílá výplň s tmavým okrajem.
fn draw_cursor(image: &mut [Rgb8Pixel], (x, y): (f32, f32)) {
    let inside = |dx: f32, dy: f32| dx >= 0.0 && dx <= dy * 0.75 && dy <= 30.0 - dx * 0.4;
    for dy in 0..31 {
        for dx in 0..22 {
            let (fx, fy) = (dx as f32, dy as f32);
            let (px, py) = ((x * SCALE) as usize + dx, (y * SCALE) as usize + dy);
            if inside(fx, fy) && px < WIDTH as usize && py < HEIGHT as usize {
                let edge = !(inside(fx - 2.0, fy) && inside(fx + 2.0, fy) && inside(fx, fy + 2.0));
                let v = if edge { 20 } else { 255 };
                image[py * WIDTH as usize + px] = Rgb8Pixel { r: v, g: v, b: v };
            }
        }
    }
}

fn main() -> Res {
    let mut args = std::env::args().skip(1);
    let (Some(ffmpeg), Some(output)) = (args.next(), args.next()) else {
        return Err("použití: demo <cesta k ffmpeg> <výstup.mp4>".into());
    };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(Offscreen {
        window: window.clone(),
        clock: clock.clone(),
    }))?;

    let data = std::env::temp_dir().join(format!("listecky-demo-{}.json", std::process::id()));
    let app = create_app(data.clone())?;
    window.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    window.set_size(PhysicalSize::new(WIDTH, HEIGHT));
    app.show()?;
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));

    let ffmpeg = Command::new(ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
        ])
        .args([
            "-s",
            &format!("{WIDTH}x{HEIGHT}"),
            "-r",
            &FPS.to_string(),
            "-i",
            "-",
        ])
        .args([
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "20",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()?;

    let mut demo = Demo {
        app,
        window,
        clock,
        pixels: vec![Rgb8Pixel::default(); (WIDTH * HEIGHT) as usize],
        mouse: (500.0, 420.0),
        ffmpeg,
    };
    scenario(&mut demo)?;

    drop(demo.ffmpeg.stdin.take());
    let status = demo.ffmpeg.wait()?;
    std::fs::remove_file(data)?;
    if status.success() {
        Ok(())
    } else {
        Err("FFmpeg skončil s chybou".into())
    }
}

fn scenario(d: &mut Demo) -> Res {
    // Dvojklik na nástěnku přidá lísteček a rovnou se do něj píše.
    d.wait(1.5)?;
    d.move_to(90.0, 130.0)?;
    for _ in 0..2 {
        d.press()?;
        d.release()?;
    }
    d.type_text("Nakoupit\n- mléko\n- rohlíky")?;

    // Další lístečky: tlačítkem a zkratkou Ctrl+N.
    d.click(920.0, 28.0)?;
    d.type_text("Odevzdat úkol z programování")?;
    d.drag(d.at(1, 50.0, 17.0), (450.0, 150.0))?;
    d.window.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    d.key('n');
    d.window.dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(d.app.get_notes().row_count(), 3);
    d.wait(0.5)?;
    d.type_text("Zavolat babičce")?;
    d.drag(d.at(2, 50.0, 17.0), (720.0, 260.0))?;

    // Změna barvy a odškrtnutí hotového úkolu.
    let (x, y) = d.at(2, 21.0 + 3.0 * 26.0, 170.0);
    d.click(x, y)?;
    assert_eq!(d.note(2).color, 3);
    let (x, y) = d.at(0, 170.0, 170.0);
    d.click(x, y)?;
    assert!(d.note(0).done);
    d.wait(0.6)?;

    // Připnutý lísteček drží na místě a leží nad ostatními.
    let (x, y) = d.at(1, 110.0, 17.0);
    d.click(x, y)?;
    assert!(d.note(1).pinned);
    let before = d.note(1);
    d.drag(d.at(1, 40.0, 17.0), (300.0, 450.0))?;
    assert_eq!(d.note(1), before);
    d.drag(d.at(2, 50.0, 17.0), (560.0, 230.0))?;
    d.wait(0.8)?;
    // Chytá se za okraj, který připnutý lísteček nezakrývá.
    d.drag(d.at(2, 180.0, 17.0), (850.0, 330.0))?;
    assert_eq!((d.note(2).x, d.note(2).y), (670.0, 257.0));

    // Smazání a vrácení.
    let (x, y) = d.at(0, 198.0, 170.0);
    d.click(x, y)?;
    assert_eq!(d.app.get_notes().row_count(), 2);
    d.wait(0.8)?;
    d.click(780.0, 28.0)?;
    assert_eq!(d.app.get_notes().row_count(), 3);
    assert!(d.note(2).done);
    d.wait(2.0)
}
