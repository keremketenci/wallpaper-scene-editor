// Puts something on a character that can be taken off, such as a blindfold, or gives it another color. The
// switch of the effect and the color are settings of the wallpaper. Written by Wallpaper Scene Editor.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}
// Left half: what it looks like. Right half: where it is, in red, and what can have another color, in green
uniform sampler2D g_Texture1; // {"label":"Accessory","default":"util/black"}

// All places are in pixels of the picture, y points down
uniform vec2 u_size; // {"material":"size","label":"Size","default":"1000 1000"}
uniform float u_room; // {"material":"room","label":"Empty edge around the picture","default":0}
// Left, top, width and height
uniform vec4 u_place; // {"material":"place","label":"Place","default":"0 0 1 1"}
// Another color, 1 or 0. With its own color it looks as it was drawn
uniform float u_painted; // {"material":"painted","label":"Has another color","default":0}
uniform vec3 u_own; // {"material":"own","label":"Own color","type":"color","default":"1 1 1"}
uniform vec3 u_color; // {"material":"color","label":"Color","type":"color","default":"1 1 1"}

float light(vec3 color) {
	return dot(color, vec3(0.299, 0.587, 0.114));
}

// Shadows stay shadows and what shines still shines, like Paint::over in accessories.rs
vec3 recolor(vec3 color) {
	vec3 off = abs(u_own - u_color);
	float change = saturate((max(off.x, max(off.y, off.z)) * 255.0 - 2.0) / 14.0);
	float now = light(color);
	float middle = clamp(light(u_own), 40.0 / 255.0, 215.0 / 255.0);
	vec3 dark = u_color * (now / middle);
	vec3 bright = u_color + (vec3(1.0, 1.0, 1.0) - u_color) * ((now - middle) / (1.0 - middle) * 0.8);
	return mix(color, mix(dark, bright, step(middle, now)), change);
}

void main() {
	vec4 color = texSample2D(g_Texture0, v_TexCoord);
	vec2 p = v_TexCoord * (u_size + 2.0 * vec2(u_room, u_room)) - vec2(u_room, u_room);
	vec2 at = (p - u_place.xy) / u_place.zw;
	if (at.x > 0.0 && at.x < 1.0 && at.y > 0.0 && at.y < 1.0) {
		vec4 worn = texSample2D(g_Texture1, vec2(at.x * 0.5, at.y));
		vec4 there = texSample2D(g_Texture1, vec2(0.5 + at.x * 0.5, at.y));
		float part = there.r;
		float alpha = mix(color.a, worn.a, part);
		color.rgb = mix(color.rgb * color.a, worn.rgb * worn.a, part) / max(alpha, 0.001);
		color.rgb = mix(color.rgb, recolor(color.rgb), there.g * u_painted);
		color.a = alpha;
	}
	gl_FragColor = color;
}
