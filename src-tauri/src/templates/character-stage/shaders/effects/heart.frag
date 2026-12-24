// A heart that glows with the beat. The script "heart.js" sets "beat" and "soft".
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}

uniform vec3 u_color; // {"material":"color","label":"Color","type":"color","default":"0.93 0.16 0.33"}
uniform float u_beat; // {"material":"beat","label":"Beat","default":0,"range":[0,1]}
uniform float u_soft; // {"material":"soft","label":"Edge","default":0.012,"range":[0,0.1]}
uniform float u_opacity; // {"material":"opacity","label":"Opacity","default":1,"range":[0,1]}

// Two circles, and a straight side from each of them to the tip. Measured on the right half:
// the middle and size of the circle, the tip, where the side touches the circle, the notch
#define CIRCLE vec2(0.52000, 0.0)
#define RADIUS 0.57500
#define TIP vec2(0.0, -1.30000)
#define TOUCH vec2(0.91908, -0.41396)
#define NOTCH vec2(0.0, 0.24541)

// The real distance to the edge, negative inside. So the edge is equally sharp and the light
// equally wide everywhere.
float distanceTo(vec2 p) {
	p.x = abs(p.x);
	vec2 c = p - CIRCLE;
	vec2 t = p - TOUCH;
	vec2 side = TIP - TOUCH;
	float along = dot(t, side);
	float toSide = length(t - side * saturate(along / dot(side, side)));
	float angle = atan2(c.y, c.x);
	float toCircle = min(length(p - NOTCH), length(t));
	if (angle > -0.80370 && angle < 2.70065) toCircle = abs(length(c) - RADIUS);
	float d = min(toSide, toCircle);
	bool inTip = p.y < 0.0 && along > 0.0 && side.x * t.y - side.y * t.x < 0.0;
	return length(c) < RADIUS || inTip ? -d : d;
}

void main() {
	vec2 p = vec2(v_TexCoord.x - 0.5, 0.5 - v_TexCoord.y) * 4.2 - vec2(0.0, 0.36);
	float d = distanceTo(p);
	float inside = saturate(0.5 - d / max(u_soft, 0.004));

	// Dark at the bottom, light at the top left, a bright rim
	vec3 color = u_color * mix(0.45, 1.12, saturate(p.y * 0.42 + 0.55));
	vec2 spot = (p - vec2(-0.5, 0.2)) * vec2(1.0, 1.7);
	color += vec3(1.0, 1.0, 1.0) * exp(-6.5 * dot(spot, spot)) * 0.42;
	color += u_color * exp(-saturate(-d) * 13.0) * 0.55;
	color += u_color * u_beat * 0.3;

	// Ends before the edge of the layer
	float edge = 1.0 - smoothstep(0.35, 1.0, d);
	float glow = exp(-max(d, 0.0) * mix(6.5, 3.6, u_beat)) * mix(0.3, 0.8, u_beat) * edge;
	vec3 light = mix(u_color, vec3(1.0, 1.0, 1.0), 0.12);
	gl_FragColor = vec4(mix(light, saturate(color), inside), max(inside, glow) * u_opacity);
}
