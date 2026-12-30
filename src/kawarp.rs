//! The moving cover behind MeeTune's themes: a port of Kawarp (MIT © 2026 Better Lyrics), the effect
//! of better-lyrics-shaders, as Aeri (GPL 3) has it. The cover, blurred, is bent by two octaves of
//! simplex noise in one pass; one song's fades into the next's.

use std::sync::{Arc, Mutex};

use eframe::egui_glow::{CallbackFn, ShaderVersion};
use eframe::glow::{self, HasContext};
use egui::{ColorImage, Color32, Painter, Rect};

const FRAGMENT: &str = r#"
precision highp float;
uniform sampler2D u_a;
uniform sampler2D u_b;
uniform float u_blend;
uniform float u_time;
uniform float u_intensity;
uniform float u_scale;
uniform float u_saturation;
uniform float u_dim;
uniform float u_most;
uniform vec3 u_base;
uniform vec2 u_resolution;
IN vec2 v_uv;
#if NEW_SHADER_INTERFACE
out vec4 frag_color;
#define FRAG frag_color
#define TEX texture
#else
#define FRAG gl_FragColor
#define TEX texture2D
#endif

vec3 mod289(vec3 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec2 mod289(vec2 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec3 permute(vec3 x) { return mod289(((x * 34.0) + 1.0) * x); }
float snoise(vec2 v) {
  const vec4 C = vec4(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
  vec2 i = floor(v + dot(v, C.yy));
  vec2 x0 = v - i + dot(i, C.xx);
  vec2 i1 = (x0.x > x0.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  vec4 x12 = x0.xyxy + C.xxzz;
  x12.xy -= i1;
  i = mod289(i);
  vec3 p = permute(permute(i.y + vec3(0.0, i1.y, 1.0)) + i.x + vec3(0.0, i1.x, 1.0));
  vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), 0.0);
  m = m * m; m = m * m;
  vec3 x = 2.0 * fract(p * C.www) - 1.0;
  vec3 h = abs(x) - 0.5;
  vec3 ox = floor(x + 0.5);
  vec3 a0 = x - ox;
  m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
  vec3 g;
  g.x = a0.x * x0.x + h.x * x0.y;
  g.yz = a0.yz * x12.xz + h.yz * x12.yw;
  return 130.0 * dot(m, g);
}
float hash(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

void main() {
  // Zoomed in, so bent edges never show where the picture ends.
  vec2 uv = (v_uv - 0.5) / u_scale + 0.5;
  vec2 w = clamp(uv, 0.0, 1.0);
  if (u_intensity != 0.0) {
    float t = u_time * 0.05;
    float middle = 1.0 - smoothstep(0.0, 0.7, length(uv - 0.5));
    float n1 = snoise(uv * 0.35 + vec2(t, t * 0.7));
    float n2 = snoise(uv * 0.35 + vec2(-t * 0.8, t * 0.5) + vec2(50.0, 50.0));
    float n3 = snoise(uv * 0.9 + vec2(t * 1.2, -t) + vec2(100.0, 0.0));
    float n4 = snoise(uv * 0.9 + vec2(-t, t * 1.1) + vec2(0.0, 100.0));
    vec2 warp = vec2(n1 * 0.65 + n3 * 0.35, n2 * 0.65 + n4 * 0.35) * middle;
    w = clamp(uv + warp * u_intensity, 0.0, 1.0);
  }
  vec3 color = mix(TEX(u_b, w).rgb, TEX(u_a, w).rgb, u_blend);
  vec2 c = v_uv - 0.5;
  color *= 1.0 - dot(c, c) * 0.3;
  const vec3 LUMA = vec3(0.299, 0.587, 0.114);
  color = clamp(mix(vec3(dot(color, LUMA)), color, u_saturation), 0.0, 1.0);
  // Dimmed into the theme's ground: black in the dark, white in the light.
  color = mix(u_base, color, u_dim);
  // No further from the ground than the text on it can stand, whatever the cover.
  float far = abs(dot(color, LUMA) - dot(u_base, LUMA));
  color = mix(u_base, color, min(1.0, u_most / max(far, 0.001)));
  // Against bands in the smooth parts.
  color += (hash(vec3(floor(v_uv * u_resolution), floor(u_time * 30.0))) - 0.5) * 0.008;
  FRAG = vec4(color, 1.0);
}
"#;

const VERTEX: &str = r#"
OUT vec2 v_uv;
void main() {
  // One triangle over everything, from the vertex's number.
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  v_uv = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const UNIFORMS: [&str; 11] = ["u_a", "u_b", "u_blend", "u_time", "u_intensity", "u_scale", "u_saturation", "u_dim", "u_most", "u_base", "u_resolution"];

/// How it is drawn this frame.
#[derive(Clone, Copy)]
pub struct Params {
    pub time: f32,
    /// How far the last cover has gone over to this one.
    pub blend: f32,
    /// How far it bends; 0: it stands still.
    pub intensity: f32,
    pub scale: f32,
    pub saturation: f32,
    /// How much of the cover there is over `base`, and how far from it at most.
    pub dim: f32,
    pub most: f32,
    pub base: Color32,
}

struct Gl {
    program: glow::Program,
    vao: glow::VertexArray,
    tex: [glow::Texture; 2],
    /// Which of `tex` has the cover of now.
    cur: usize,
    at: [Option<glow::UniformLocation>; UNIFORMS.len()],
}

#[derive(Clone, Default)]
pub struct Kawarp(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    gl: Option<Gl>,
    /// It didn't compile here: nothing is drawn, and the ground stays.
    failed: bool,
    /// A cover not uploaded yet.
    next: Option<ColorImage>,
}

impl Kawarp {
    /// A new cover: any picture; it is made small and blurred here.
    pub fn set(&self, img: &ColorImage) {
        self.0.lock().unwrap().next = Some(soft(img));
    }

    pub fn paint(&self, p: &Painter, rect: Rect, how: Params) {
        let me = self.0.clone();
        let draw = CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let me = &mut *me.lock().unwrap();
            if me.gl.is_none() && !me.failed {
                me.gl = Gl::new(gl).inspect_err(|e| log::warn!("The moving cover: {e}")).ok();
                me.failed = me.gl.is_none();
            }
            let next = me.next.take_if(|_| me.gl.is_some());
            let Some(g) = &mut me.gl else { return };
            if let Some(img) = next {
                g.upload(gl, &img);
            }
            let v = info.viewport_in_pixels();
            g.draw(gl, how, [v.width_px as f32, v.height_px as f32]);
        });
        p.add(egui::PaintCallback { rect, callback: Arc::new(draw) });
    }

    pub fn destroy(&self, gl: &glow::Context) {
        if let Some(g) = self.0.lock().unwrap().gl.take() {
            // SAFETY: called with the window's GL context current, as `App::on_exit` is.
            unsafe {
                gl.delete_program(g.program);
                gl.delete_vertex_array(g.vao);
                g.tex.iter().for_each(|t| gl.delete_texture(*t));
            }
        }
    }
}

impl Gl {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let v = ShaderVersion::get(gl);
        let new = v.is_new_shader_interface();
        let head = |vertex: bool| {
            let io = match (new, vertex) {
                (true, true) => "#define OUT out\n",
                (true, false) => "#define IN in\n",
                (false, true) => "#define OUT varying\n",
                (false, false) => "#define IN varying\n",
            };
            format!("{}\n#define NEW_SHADER_INTERFACE {}\n{io}", v.version_declaration(), i32::from(new))
        };
        // SAFETY: the context is current while egui paints; what fails half way is deleted.
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            let mut built = || -> Result<(), String> {
                for (kind, text) in [(glow::VERTEX_SHADER, head(true) + VERTEX), (glow::FRAGMENT_SHADER, head(false) + FRAGMENT)] {
                    let s = gl.create_shader(kind)?;
                    shaders.push(s);
                    gl.shader_source(s, &text);
                    gl.compile_shader(s);
                    if !gl.get_shader_compile_status(s) {
                        return Err(gl.get_shader_info_log(s));
                    }
                    gl.attach_shader(program, s);
                }
                gl.link_program(program);
                if gl.get_program_link_status(program) { Ok(()) } else { Err(gl.get_program_info_log(program)) }
            };
            let built = built();
            for s in shaders {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }
            if let Err(e) = built {
                gl.delete_program(program);
                return Err(e);
            }
            let vao = gl.create_vertex_array()?;
            let tex = [gl.create_texture()?, gl.create_texture()?];
            for t in tex {
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
                }
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&[0, 0, 0, 255])));
            }
            Ok(Self { program, vao, tex, cur: 0, at: UNIFORMS.map(|u| gl.get_uniform_location(program, u)) })
        }
    }

    fn upload(&mut self, gl: &glow::Context, img: &ColorImage) {
        self.cur = 1 - self.cur;
        let px: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        // SAFETY: as in `new`; `px` holds the whole picture.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tex[self.cur]));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, img.size[0] as i32, img.size[1] as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&px)));
        }
    }

    fn draw(&self, gl: &glow::Context, how: Params, [w, h]: [f32; 2]) {
        let [r, g, b, _] = how.base.to_array().map(|c| c as f32 / 255.0);
        // SAFETY: as in `new`; egui sets up its own state again after a callback.
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            for (unit, tex) in [(0, self.tex[self.cur]), (1, self.tex[1 - self.cur])] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.uniform_1_i32(self.at[unit as usize].as_ref(), unit as i32);
            }
            gl.active_texture(glow::TEXTURE0);
            for (i, v) in [how.blend, how.time, how.intensity, how.scale, how.saturation, how.dim, how.most].into_iter().enumerate() {
                gl.uniform_1_f32(self.at[2 + i].as_ref(), v);
            }
            gl.uniform_3_f32(self.at[9].as_ref(), r, g, b);
            gl.uniform_2_f32(self.at[10].as_ref(), w, h);
            gl.disable(glow::BLEND);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.enable(glow::BLEND);
        }
    }
}

/// A side of the picture that is bent.
const SIDE: usize = 64;

/// 64 by 64, blurred all over: three passes of a box are close to a gaussian.
fn soft(img: &ColorImage) -> ColorImage {
    let rgb: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    let small = image::RgbImage::from_raw(img.size[0] as u32, img.size[1] as u32, rgb).unwrap_or_else(|| image::RgbImage::new(1, 1));
    let small = image::imageops::resize(&small, SIDE as u32, SIDE as u32, image::imageops::FilterType::Triangle);
    let mut px: Vec<[f32; 3]> = small.pixels().map(|p| p.0.map(f32::from)).collect();
    const R: isize = 5;
    for pass in 0..6 {
        let step = if pass % 2 == 0 { 1 } else { SIDE };
        let from = px.clone();
        for (i, out) in px.iter_mut().enumerate() {
            let (line, at) = if step == 1 { (i - i % SIDE, i % SIDE) } else { (i % SIDE, i / SIDE) };
            let mut sum = [0.0; 3];
            for k in -R..=R {
                let c = from[line + step * (at as isize + k).clamp(0, SIDE as isize - 1) as usize];
                sum.iter_mut().zip(c).for_each(|(s, c)| *s += c);
            }
            *out = sum.map(|s| s / (2 * R + 1) as f32);
        }
    }
    ColorImage::from_rgb([SIDE, SIDE], &px.iter().flatten().map(|v| v.round() as u8).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_is_blurred_and_keeps_its_light() {
        let mut img = ColorImage::filled([16, 9], Color32::BLACK);
        img.pixels.iter_mut().enumerate().filter(|(i, _)| i % 16 >= 8).for_each(|(_, c)| *c = Color32::WHITE);
        let out = soft(&img);
        assert_eq!(out.size, [SIDE, SIDE]);
        let row: Vec<u8> = out.pixels[..SIDE].iter().map(|c| c.r()).collect();
        assert!(row[0] < 5 && row[SIDE - 1] > 250 && row.windows(2).all(|w| w[0] <= w[1]) && row.windows(2).all(|w| w[1] - w[0] < 20), "{row:?}");
        // One pixel, or none, is a picture too.
        assert_eq!(soft(&ColorImage::filled([1, 1], Color32::RED)).pixels[9], Color32::RED);
        soft(&ColorImage::default());
    }
}
