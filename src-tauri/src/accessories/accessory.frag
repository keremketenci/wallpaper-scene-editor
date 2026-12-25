// Puts something on a character that can be taken off, such as a blindfold. The switch of the effect is a
// setting of the wallpaper. Written by Wallpaper Scene Editor.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}
// Left half: what it looks like. Right half: where it is, white on black
uniform sampler2D g_Texture1; // {"label":"Accessory","default":"util/black"}

// All places are in pixels of the picture, y points down
uniform vec2 u_size; // {"material":"size","label":"Size","default":"1000 1000"}
uniform float u_room; // {"material":"room","label":"Empty edge around the picture","default":0}
// Left, top, width and height
uniform vec4 u_place; // {"material":"place","label":"Place","default":"0 0 1 1"}

void main() {
	vec4 color = texSample2D(g_Texture0, v_TexCoord);
	vec2 p = v_TexCoord * (u_size + 2.0 * vec2(u_room, u_room)) - vec2(u_room, u_room);
	vec2 at = (p - u_place.xy) / u_place.zw;
	if (at.x > 0.0 && at.x < 1.0 && at.y > 0.0 && at.y < 1.0) {
		vec4 worn = texSample2D(g_Texture1, vec2(at.x * 0.5, at.y));
		float part = texSample2D(g_Texture1, vec2(0.5 + at.x * 0.5, at.y)).r;
		float alpha = mix(color.a, worn.a, part);
		color.rgb = mix(color.rgb * color.a, worn.rgb * worn.a, part) / max(alpha, 0.001);
		color.a = alpha;
	}
	gl_FragColor = color;
}
