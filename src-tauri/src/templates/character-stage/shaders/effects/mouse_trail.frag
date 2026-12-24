// Shows the trail: a bright middle with a soft glow around it.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}

uniform vec3 u_color; // {"material":"color","label":"Color","type":"color","default":"1 0.5 0.18"}
uniform vec2 u_from; // {"material":"from","label":"From","default":"0 0"}
uniform vec2 u_to; // {"material":"to","label":"To","default":"0 0"}
uniform float u_power; // {"material":"power","label":"Power","default":0}
uniform float u_radius; // {"material":"radius","label":"Radius","default":30}

void main() {
	float height = texSample2D(g_Texture0, v_TexCoord).r;
	// The curve ends half a frame behind the mouse, this is the rest of the way
	vec2 p = v_TexCoord * vec2(1920.0, 1080.0) - u_from;
	vec2 way = u_to - u_from;
	float along = saturate(dot(p, way) / max(dot(way, way), 0.0001));
	height = saturate(max(height, u_power - length(p - way * along) / u_radius));

	float middle = smoothstep(0.62, 0.95, height);
	float glow = height * height * (3.0 - 2.0 * height);
	gl_FragColor = vec4(mix(u_color, vec3(1.0, 1.0, 1.0), middle * 0.75), saturate(glow * 0.6 + middle * 0.4));
}
