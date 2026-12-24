// Adds the newest piece of the trail and lets the rest shrink. Every pixel holds a height: 1 in the
// middle of a fresh trail, falling towards its edge. Lowering all of it makes the trail thinner.
// The piece is a curve through the last three places of the mouse, so there are no gaps and no
// corners, no matter how many frames per second there are.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}

uniform vec2 u_from; // {"material":"from","label":"From","default":"0 0"}
uniform vec2 u_bend; // {"material":"bend","label":"Bend","default":"0 0"}
uniform vec2 u_to; // {"material":"to","label":"To","default":"0 0"}
uniform vec2 u_power; // {"material":"power","label":"Power at both ends","default":"0 0"}
uniform float u_fade; // {"material":"fade","label":"Fade","default":0}
uniform float u_radius; // {"material":"radius","label":"Radius","default":30}

void main() {
	float height = texSample2D(g_Texture0, v_TexCoord).r - u_fade;
	vec2 p = v_TexCoord * vec2(1920.0, 1080.0);

	vec2 low = min(u_from, min(u_bend, u_to)) - u_radius;
	vec2 high = max(u_from, max(u_bend, u_to)) + u_radius;
	if (max(u_power.x, u_power.y) > 0.0 && p.x > low.x && p.y > low.y && p.x < high.x && p.y < high.y) {
		vec2 a = u_from;
		for (int i = 1; i <= 10; i++) {
			float t = float(i) * 0.1;
			vec2 b = mix(mix(u_from, u_bend, t), mix(u_bend, u_to, t), t);
			vec2 way = b - a;
			float along = saturate(dot(p - a, way) / max(dot(way, way), 0.0001));
			float power = mix(u_power.x, u_power.y, t - 0.1 + along * 0.1);
			height = max(height, power - length(p - a - way * along) / u_radius);
			a = b;
		}
	}
	gl_FragColor = vec4(saturate(height), 0.0, 0.0, 1.0);
}
