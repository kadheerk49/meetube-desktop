//! Liquid glass, behind the menus: what is already on the screen there, copied, blurred, bent at
//! the edges and lit, on the graphics card. Works over anything: a video, a page, another menu.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui_glow::{CallbackFn, ShaderVersion};
use eframe::glow::{self, HasContext};
use egui::{Color32, Painter, Rect, Shape};

/// One sheet of it. Lengths are in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pane {
    pub radius: f32,
    /// Over what is behind, and how much of it: 0 none, 1 nothing else.
    pub tint: Color32,
    pub cover: f32,
    pub blur: f32,
    /// How far the edges bend what is behind them.
    pub bend: f32,
    pub dark: bool,
}

/// The light (linear, 0 to 1) that text on glass can stand behind it: at most this in the dark
/// theme, at least that in the light one. The shader keeps to it over any picture.
pub const DARK_MOST: f32 = 0.105;
pub const LIGHT_LEAST: f32 = 0.42;
/// The shadow round it.
const SHADOW: f32 = 30.0;

/// The graphics card can't do it: menus are solid.
static FAILED: AtomicBool = AtomicBool::new(false);
/// One window, so one of each: the program, the empty vertex array and the copy.
static GL: OnceLock<Option<(glow::Program, glow::VertexArray, glow::Texture)>> = OnceLock::new();

pub fn works() -> bool {
    !FAILED.load(Ordering::Relaxed)
}

/// The glass at `rect`, to be painted before what is on it.
pub fn shape(p: &Painter, rect: Rect, pane: Pane) -> Shape {
    let fade = p.opacity();
    let callback = CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let made = GL.get_or_init(|| match unsafe { build(gl) } {
            Ok(made) => Some(made),
            Err(e) => {
                log::warn!("No glass behind menus: {e}");
                FAILED.store(true, Ordering::Relaxed);
                None
            }
        });
        if let Some(made) = made {
            // SAFETY: plain GL calls on the context being painted with; egui puts its state back.
            unsafe { paint(gl, *made, &info, rect, pane, fade) }
        }
    });
    Shape::Callback(egui::PaintCallback {
        rect: rect.expand(SHADOW),
        callback: std::sync::Arc::new(callback),
    })
}

unsafe fn build(
    gl: &glow::Context,
) -> Result<(glow::Program, glow::VertexArray, glow::Texture), String> {
    let version = ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err(format!("{version:?} is too old"));
    }
    unsafe {
        let program = gl.create_program()?;
        for (kind, code) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, FRAGMENT),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(
                shader,
                &format!(
                    "{}precision highp float;\n{code}",
                    version.version_declaration()
                ),
            );
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        for (k, v) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
        Ok((program, gl.create_vertex_array()?, tex))
    }
}

unsafe fn paint(
    gl: &glow::Context,
    (program, vao, tex): (glow::Program, glow::VertexArray, glow::Texture),
    info: &egui::PaintCallbackInfo,
    rect: Rect,
    pane: Pane,
    fade: f32,
) {
    let ppp = info.pixels_per_point;
    let [w, h] = info.screen_size_px.map(|v| v as f32);
    // GL counts from the bottom.
    let (centre, half) = (rect.center() * ppp, rect.size() * ppp / 2.0);
    let centre = egui::pos2(centre.x, h - centre.y);
    let reach = pane.blur * ppp + 2.0;
    let (l, b) = (
        (centre.x - half.x - reach).clamp(0.0, w).floor(),
        (centre.y - half.y - reach).clamp(0.0, h).floor(),
    );
    let (r, t) = (
        (centre.x + half.x + reach).clamp(0.0, w).ceil(),
        (centre.y + half.y + reach).clamp(0.0, h).ceil(),
    );
    if r - l < 1.0 || t - b < 1.0 {
        return;
    }
    let [tr, tg, tb, _] = pane.tint.to_array().map(|v| v as f32 / 255.0);
    unsafe {
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.copy_tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGB,
            l as i32,
            b as i32,
            (r - l) as i32,
            (t - b) as i32,
            0,
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.use_program(Some(program));
        let at = |name| gl.get_uniform_location(program, name);
        gl.uniform_1_i32(at("behind").as_ref(), 0);
        gl.uniform_4_f32(at("from").as_ref(), l, b, r - l, t - b);
        gl.uniform_4_f32(at("sheet").as_ref(), centre.x, centre.y, half.x, half.y);
        gl.uniform_4_f32(at("tint").as_ref(), tr, tg, tb, pane.cover);
        gl.uniform_4_f32(
            at("shape").as_ref(),
            pane.radius.min(rect.height() / 2.0) * ppp,
            pane.blur * ppp,
            pane.bend * ppp,
            ppp,
        );
        gl.uniform_4_f32(
            at("light").as_ref(),
            DARK_MOST,
            LIGHT_LEAST,
            if pane.dark { 1.0 } else { 0.0 },
            fade,
        );
        gl.bind_vertex_array(Some(vao));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}

const VERTEX: &str = "void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }";

const FRAGMENT: &str = "
uniform sampler2D behind;
uniform vec4 from, sheet, tint, shape, light;
out vec4 colour;

// How far p is outside the sheet.
float outside(vec2 p) {
    vec2 q = abs(p) - sheet.zw + shape.x;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - shape.x;
}

void main() {
    float px = shape.w;
    vec2 p = gl_FragCoord.xy - sheet.xy;
    float d = outside(p);
    float cover = clamp(0.5 - d, 0.0, 1.0);

    // The shadow falls a little below, and never under the glass.
    float s = clamp(1.0 - outside(p + vec2(0.0, 6.0 * px)) / (22.0 * px), 0.0, 1.0);
    float shadow = s * s * mix(0.13, 0.38, light.z);

    // Outwards. The edge is a lens: the closer to it, the further in it looks.
    vec2 out_ = vec2(outside(p + vec2(1.0, 0.0)) - outside(p - vec2(1.0, 0.0)), outside(p + vec2(0.0, 1.0)) - outside(p - vec2(0.0, 1.0)));
    out_ = out_ / max(length(out_), 0.001);
    float e = clamp(1.0 + d / (16.0 * px), 0.0, 1.0);
    vec2 at = gl_FragCoord.xy - out_ * shape.z * (1.0 - sqrt(max(1.0 - e * e, 0.0)));

    // A spiral of samples, each from a copy small enough that none shows on its own.
    vec3 c = vec3(0.0);
    float lod = max(log2(shape.y / 3.0), 0.0);
    for (int i = 0; i < 24; i++) {
        float a = float(i) * 2.4;
        vec2 o = vec2(cos(a), sin(a)) * shape.y * sqrt((float(i) + 0.5) / 24.0);
        c += textureLod(behind, (at + o - from.xy) / from.zw, lod).rgb;
    }
    c /= 24.0;
    // Glass takes the edge off a colour; this gives it back.
    c = clamp(mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 1.45), 0.0, 1.0);
    c = mix(c, tint.rgb, tint.a);

    // Lit from above.
    c += (1.0 - c) * 0.07 * smoothstep(sheet.w - 90.0 * px, sheet.w, p.y);

    // No lighter, or darker, than the text on it can stand: squeezed into that rather than cut
    // off at it, so a bright picture keeps its shapes.
    c = pow(c, vec3(2.2));
    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    if (light.z > 0.5) {
        c *= min(1.0, light.x * pow(l, 0.4) / max(l, 0.0001));
    } else {
        c = 1.0 - (1.0 - c) * min(1.0, (1.0 - light.y) * pow(1.0 - l, 0.4) / max(1.0 - l, 0.0001));
    }
    c = pow(c, vec3(1.0 / 2.2));

    // The rim, brightest where it faces the light and where that comes out again.
    float rim = smoothstep(-1.6 * px, -0.4 * px, d);
    float face = abs(dot(out_, normalize(vec2(-0.5, 0.86))));
    c = mix(c, vec3(1.0), rim * mix(0.5, 0.12 + 0.42 * face * face, light.z));

    float a = max(cover, shadow * (1.0 - cover)) * light.w;
    colour = vec4(c * cover * light.w, a);
}
";
