// Bars at the right edge: the low tones in the middle, the left channel upwards, the right one down.
// The script "audio_bars.js" turns the layer for the other sides.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}
uniform vec4 g_Texture0Resolution;
uniform float g_AudioSpectrum64Left[64];
uniform float g_AudioSpectrum64Right[64];

uniform vec3 u_color; // {"material":"color","label":"Color","type":"color","default":"0.17 0.31 0.3"}
uniform float u_count; // {"material":"count","label":"Bars","default":95,"range":[1,200]}
uniform float u_spacing; // {"material":"spacing","label":"Spacing","default":0.5,"range":[0,1]}
uniform float u_stretch; // {"material":"stretch","label":"Stretched layer","default":1,"range":[0.5,4]}
uniform float u_opacity; // {"material":"opacity","label":"Opacity","default":1,"range":[0,1]}

void main() {
	// In pixels of the scene; the layer has more. Keeps the ends round in a stretched layer
	vec2 size = vec2(440.0, 1080.0 * max(u_stretch, 0.1));
	float count = max(2.0, floor(u_count));
	float row = v_TexCoord.y * count;
	float bar = floor(row);
	float height = size.y / count;

	float away = (bar + 0.5) / count * 2.0 - 1.0;
	// More room for the low tones, where most of the music is
	float tone = pow(abs(away), 1.35) * 62.0;
	int i = int(tone);
	int before = max(i - 1, 0);
	int after = min(i + 1, 63);
	int last = min(i + 2, 63);
	// Smoothed with the neighbours, so the outline is a flowing curve
	float t = frac(tone);
	vec4 near = vec4((1.0 - t) * 0.25, 0.5 - t * 0.25, 0.25 + t * 0.25, t * 0.25);
	float left = dot(near, vec4(g_AudioSpectrum64Left[before], g_AudioSpectrum64Left[i], g_AudioSpectrum64Left[after], g_AudioSpectrum64Left[last]));
	float right = dot(near, vec4(g_AudioSpectrum64Right[before], g_AudioSpectrum64Right[i], g_AudioSpectrum64Right[after], g_AudioSpectrum64Right[last]));
	float loud = pow(saturate(away < 0.0 ? left : right), 1.7);

	float thick = max(1.0, height * (1.0 - saturate(u_spacing) * 0.92)) * 0.5;
	float far = 3.0 + loud * (size.x - thick - 6.0);
	vec2 p = vec2((1.0 - v_TexCoord.x) * size.x, (frac(row) - 0.5) * height);
	float d = length(vec2(max(p.x - far, 0.0), p.y)) - thick;
	float a = saturate(0.5 - d * g_Texture0Resolution.x / size.x);
	gl_FragColor = vec4(u_color * mix(0.8, 1.3, saturate(p.x / size.x)), a * u_opacity);
}
