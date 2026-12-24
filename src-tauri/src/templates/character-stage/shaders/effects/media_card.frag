// Card of the media display: background, album cover, pause sign and progress.
// Positions are pixels from the middle of the layer, y points up. The script "media.js" sets them.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}
// The default must differ from the texture in scene.json: the editor leaves out values that equal
// the default, and without a texture there the cover stays black
uniform sampler2D g_Texture1; // {"label":"Cover","default":"util/white"}
uniform sampler2D g_Texture2; // {"label":"Previous cover","default":"util/white"}
uniform vec4 g_Texture0Resolution;
uniform vec4 g_Texture1Resolution;
uniform vec4 g_Texture2Resolution;

uniform vec4 u_card; // {"material":"card","label":"Half width, half height, radius, visible","default":"300 90 32 1"}
uniform vec4 u_cover; // {"material":"cover","label":"X, y, half size, radius","default":"200 0 78 22"}
uniform vec4 u_bar; // {"material":"bar","label":"Left, right, y, half height","default":"-250 80 -58 3"}
uniform vec4 u_state; // {"material":"state","label":"Progress, cover fade, pause, has cover","default":"0.4 1 0 1"}
uniform float u_opacity; // {"material":"opacity","label":"Opacity","default":1,"range":[0,1]}
uniform vec3 u_back; // {"material":"back","label":"Background","type":"color","default":"0.09 0.1 0.12"}
uniform vec3 u_second; // {"material":"second","label":"Second color","type":"color","default":"0.09 0.1 0.12"}
uniform vec3 u_text; // {"material":"text","label":"Text","type":"color","default":"1 1 1"}

// Distance to a rectangle with round corners, negative inside
float box(vec2 p, vec2 halfSize, float radius) {
	vec2 q = abs(p) - halfSize + vec2(radius, radius);
	return length(max(q, vec2(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

float cut(float d) {
	return saturate(0.5 - d * 0.6);
}

vec4 over(vec4 below, vec3 color, float a) {
	float all = a + below.a * (1.0 - a);
	return vec4((color * a + below.rgb * below.a * (1.0 - a)) / max(all, 0.0001), all);
}

// The middle square of a picture that may be wider or higher
vec2 square(vec2 uv, vec4 resolution) {
	vec2 real = max(resolution.zw, vec2(1.0, 1.0));
	vec2 part = min(real.x, real.y) / real;
	return ((uv - 0.5) * part + 0.5) * real / max(resolution.xy, vec2(1.0, 1.0));
}

void main() {
	vec2 size = g_Texture0Resolution.xy;
	vec2 p = vec2(v_TexCoord.x - 0.5, 0.5 - v_TexCoord.y) * size;
	vec4 color = vec4(0.0, 0.0, 0.0, 0.0);

	// Shadow, background with a light edge
	float d = box(p, u_card.xy, u_card.z);
	float shadow = box(p + vec2(0.0, 8.0), u_card.xy, u_card.z);
	color.a = 0.32 * exp(-max(shadow, 0.0) * 0.09) * step(0.0, d) * u_card.w;
	float across = saturate(p.x / (2.0 * u_card.x) + 0.5 - p.y / (4.0 * u_card.y));
	vec3 back = mix(u_back, mix(u_back, u_second, 0.45), across);
	color = over(color, back, cut(d) * 0.72 * u_card.w);
	color = over(color, vec3(1.0, 1.0, 1.0), cut(abs(d + 1.5) - 1.0) * 0.10 * u_card.w);

	// Cover
	if (u_cover.z > 1.0) {
		vec2 c = p - u_cover.xy;
		float edge = box(c, vec2(u_cover.z, u_cover.z), u_cover.w);
		vec2 uv = saturate(vec2(c.x, -c.y) / (2.0 * u_cover.z) + 0.5);
		vec3 current = texSample2D(g_Texture1, square(uv, g_Texture1Resolution)).rgb;
		vec3 previous = texSample2D(g_Texture2, square(uv, g_Texture2Resolution)).rgb;

		// A note while there is no cover
		vec2 n = c / u_cover.z;
		float note = min(length(n - vec2(-0.2, -0.26)) - 0.13, length(n - vec2(0.24, -0.18)) - 0.13);
		note = min(note, box(n - vec2(-0.1, 0.05), vec2(0.03, 0.31), 0.01));
		note = min(note, box(n - vec2(0.34, 0.13), vec2(0.03, 0.31), 0.01));
		note = min(note, box(n - vec2(0.12, 0.37 + (n.x - 0.12) * 0.18), vec2(0.25, 0.06), 0.01));
		vec3 none = mix(mix(u_back, vec3(1.0, 1.0, 1.0), 0.08), u_text, cut(note * u_cover.z) * 0.6);

		float fade = smoothstep(0.0, 1.0, u_state.y);
		vec3 picture = mix(none, mix(previous, current, fade), u_state.w);

		// Paused: darker, with two bars
		float sign = min(box(c - vec2(-0.17, 0.0) * u_cover.z, vec2(0.08, 0.27) * u_cover.z, 0.05 * u_cover.z),
			box(c - vec2(0.17, 0.0) * u_cover.z, vec2(0.08, 0.27) * u_cover.z, 0.05 * u_cover.z));
		picture = mix(picture, picture * 0.42, u_state.z);
		picture = mix(picture, vec3(1.0, 1.0, 1.0), cut(sign) * u_state.z * 0.92);
		color = over(color, picture, cut(edge));
	}

	// Progress
	if (u_bar.w > 0.0) {
		float middle = (u_bar.x + u_bar.y) * 0.5, wide = (u_bar.y - u_bar.x) * 0.5;
		float track = box(p - vec2(middle, u_bar.z), vec2(wide, u_bar.w), u_bar.w);
		float head = mix(u_bar.x, u_bar.y, u_state.x);
		color = over(color, u_text, cut(track) * 0.24);
		color = over(color, u_text, cut(track) * saturate(head - p.x + 0.5) * 0.95);
		color = over(color, u_text, cut(length(p - vec2(head, u_bar.z)) - u_bar.w * 2.2));
	}

	gl_FragColor = vec4(color.rgb, color.a * u_opacity);
}
