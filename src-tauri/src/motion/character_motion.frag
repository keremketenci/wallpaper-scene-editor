// Moves a still picture of a character: breathing, a slight sway, loose hair and blinking. Where these
// are is told by a few points on the picture and a mask, so it works for every pose. The script
// "characters_motion.js" sets the values that change over time. Wallpaper Scene Editor uses this file
// for its preview too, so it only has what both kinds of shaders know.
varying vec2 v_TexCoord;

uniform sampler2D g_Texture0; // {"hidden":true}
// Green: hair and ribbons, as painted. Red: where they can move, with soft edges. Blue: how close skin
// and clothes are, see "mask" in motion.rs.
uniform sampler2D g_Texture1; // {"label":"Mask","mode":"opacitymask","default":"util/black"}

// All places are in pixels of the picture, y points down
uniform vec2 u_size; // {"material":"size","label":"Size","default":"1000 1000"}
uniform float u_room; // {"material":"room","label":"Empty edge around the picture","default":0}
// 1 for the left, top, right and lower edge if the character is cut off there
uniform vec4 u_cut; // {"material":"cut","label":"Cut off edges","default":"1 1 1 1"}
uniform vec4 u_legs; // {"material":"legs","label":"Feet and waist","default":"500 1000 500 600"}
uniform vec4 u_joints; // {"material":"joints","label":"Knees and hips","default":"500 800 500 650"}
uniform vec4 u_chest; // {"material":"chest","label":"Chest and neck","default":"500 400 500 300"}
// Where the neck meets the head. The same place as the neck: the neck is as straight as the body
uniform vec2 u_head; // {"material":"head","label":"Head","default":"500 300"}
uniform float u_width; // {"material":"width","label":"Half of the chest","default":100}
uniform vec2 u_across; // {"material":"across","label":"Direction of the chest","default":"1 0"}
uniform vec3 u_hair; // {"material":"hair","label":"Top and length of the hair","default":"500 100 200"}
// For each eye: both corners, the highest point of the upper lashes and the lowest one of the eye
uniform vec4 u_corners1; // {"material":"corners1","label":"Corners of eye 1","default":"0 0 0 0"}
uniform vec4 u_lids1; // {"material":"lids1","label":"Lids of eye 1","default":"0 0 0 0"}
uniform vec4 u_corners2; // {"material":"corners2","label":"Corners of eye 2","default":"0 0 0 0"}
uniform vec4 u_lids2; // {"material":"lids2","label":"Lids of eye 2","default":"0 0 0 0"}
// Skin above and below each eye, each at the left, in the middle and at the right
uniform vec3 u_above1a; // {"material":"above1a","label":"Skin above eye 1, left","default":"0.8 0.7 0.6"}
uniform vec3 u_above1b; // {"material":"above1b","label":"Skin above eye 1, middle","default":"0.8 0.7 0.6"}
uniform vec3 u_above1c; // {"material":"above1c","label":"Skin above eye 1, right","default":"0.8 0.7 0.6"}
uniform vec3 u_below1a; // {"material":"below1a","label":"Skin below eye 1, left","default":"0.8 0.7 0.6"}
uniform vec3 u_below1b; // {"material":"below1b","label":"Skin below eye 1, middle","default":"0.8 0.7 0.6"}
uniform vec3 u_below1c; // {"material":"below1c","label":"Skin below eye 1, right","default":"0.8 0.7 0.6"}
uniform vec3 u_above2a; // {"material":"above2a","label":"Skin above eye 2, left","default":"0.8 0.7 0.6"}
uniform vec3 u_above2b; // {"material":"above2b","label":"Skin above eye 2, middle","default":"0.8 0.7 0.6"}
uniform vec3 u_above2c; // {"material":"above2c","label":"Skin above eye 2, right","default":"0.8 0.7 0.6"}
uniform vec3 u_below2a; // {"material":"below2a","label":"Skin below eye 2, left","default":"0.8 0.7 0.6"}
uniform vec3 u_below2b; // {"material":"below2b","label":"Skin below eye 2, middle","default":"0.8 0.7 0.6"}
uniform vec3 u_below2c; // {"material":"below2c","label":"Skin below eye 2, right","default":"0.8 0.7 0.6"}
uniform float u_lash; // {"material":"lash","label":"Thickness of the lashes","default":0.38}

// Sway, breathing, hair and the ripples in it: 1 is normal, 0 is none
uniform vec4 u_strength; // {"material":"strength","label":"Strength","default":"1 1 1 1"}
uniform float u_lower; // {"material":"lower","label":"Strength of hips and legs","default":1}

// Lean, hip, head and breath
uniform vec4 u_body; // {"material":"body","label":"Body","default":"0 0 0 0"}
// Knees, and how much lower the body is
uniform vec2 u_step; // {"material":"step","label":"Step","default":"0 0"}
// Push of the wind, strength of the ripples and their two phases
uniform vec4 u_wind; // {"material":"wind","label":"Wind","default":"0 0 0 0"}
uniform float u_blink; // {"material":"blink","label":"Blink","default":0}

vec4 picture(vec2 p) {
	return texSample2D(g_Texture0, (p + vec2(u_room, u_room)) / (u_size + 2.0 * vec2(u_room, u_room)));
}

// Up to about two thirds of "most" everything stays as it is, more than that is never reached. All
// settings at their ends together would tear the character apart.
vec2 atMost(vec2 offset, float most) {
	float part = dot(offset, offset) / (most * most);
	return offset / pow(1.0 + part * part, 0.25);
}

float bell(float x) {
	return exp(-x * x);
}

// How far the body goes to the side at a height, 0 at the feet and 1 at the neck. "much": lean, hips and
// knees, "joints": how high the knees and the hips are
float swing(float height, vec3 much, vec2 joints) {
	// The weight goes from one leg to the other
	float hips = much.y * 0.045 * bell((height - joints.y) / 0.24);
	float knees = much.z * 0.035 * bell((height - joints.x) / 0.2);
	return much.x * 0.05 * pow(height, 1.5) + (hips + knees) * smoothstep(0.0, 0.3, height);
}

// One piece of the line through the body, from a to b. It keeps its length and only turns, so what is on it
// moves at a right angle to it. "start" is how long the line is up to a, "before" its swing there and "base"
// where it went. "sum" gets the offset and the height for this point: the closer the piece, the more it counts.
void bone(vec2 p, vec2 a, vec2 b, float torso, float whole, vec3 much, vec2 joints, inout float start, inout float before, inout vec2 base, inout vec4 sum) {
	float long_ = length(b - a);
	if (long_ < 1.0) return;
	vec2 way = (b - a) / long_;
	vec2 side = vec2(-way.y, way.x) * torso;
	float along = dot(p - a, way);
	float away = length(p - a - way * clamp(along, 0.0, long_)) / torso;
	float near = min(long_ / torso * 5.0, 1.0) / pow(away * away + 0.01, 2.0);
	float height = clamp((start + along) / whole, 0.0, 1.5);
	sum += near * vec4(base + side * (swing(height, much, joints) - before), height, 1.0);
	start += long_;
	float after = swing(start / whole, much, joints);
	base += side * (after - before);
	before = after;
}

// How far the body moves at a point. "bodyOffset" in motion_state.js is the same in JavaScript.
vec2 bodyOffset(vec2 p) {
	vec4 body = u_body * vec4(u_strength.x, u_lower, u_strength.x, u_strength.y);
	vec2 feet = u_legs.xy;
	vec2 knees = u_joints.xy;
	vec2 hips = u_joints.zw;
	vec2 waist = u_legs.zw;
	vec2 chest = u_chest.xy;
	vec2 neck = u_chest.zw;
	float torso = max(length(neck - waist), 1.0);
	vec2 step_ = u_step * u_lower;

	// From the feet to the head: leans like something that stands on the floor
	float knee = length(knees - feet);
	float hip = knee + length(hips - knees);
	float belt = hip + length(waist - hips);
	float whole = max(belt + length(chest - waist) + length(neck - chest), 1.0);
	vec2 joints = vec2(knee, hip) / whole;
	belt = clamp(belt / whole, 0.1, 0.95);
	vec3 much = vec3(body.x, body.y, step_.x);
	float start = 0.0;
	float before = 0.0;
	vec2 base = vec2(0.0, 0.0);
	vec4 sum = vec4(0.0, 0.0, 0.0, 0.0);
	bone(p, feet, knees, torso, whole, much, joints, start, before, base, sum);
	bone(p, knees, hips, torso, whole, much, joints, start, before, base, sum);
	bone(p, hips, waist, torso, whole, much, joints, start, before, base, sum);
	bone(p, waist, chest, torso, whole, much, joints, start, before, base, sum);
	bone(p, chest, neck, torso, whole, much, joints, start, before, base, sum);
	bone(p, neck, u_head, torso, whole, much, joints, start, before, base, sum);
	sum /= max(sum.w, 0.0001);
	vec2 offset = sum.xy;
	float height = sum.z;
	offset -= normalize(neck - feet + vec2(0.0, -0.001)) * torso * step_.y * 0.016 * smoothstep(0.0, belt * 0.8, height);

	// The head turns around the neck
	vec2 spine = (neck - waist) / torso;
	float along = (height - belt) / (1.0 - belt);
	vec2 fromNeck = p - neck;
	float turn = smoothstep(0.98, 1.5, along);
	vec2 bent = u_head - neck;
	float reach = length(bent);
	// A neck that leans to one side bends in its own direction. The shoulder on that side stays where it is
	if (reach > 1.0) turn = smoothstep(-0.2, 1.6, dot(fromNeck, bent) / (reach * reach)) * smoothstep(0.85, 1.15, along);
	offset += vec2(-fromNeck.y, fromNeck.x) * body.z * 0.033 * turn;

	// Breathing in lifts the shoulders and what is on them and widens the rib cage
	float lift = smoothstep(0.05, 0.8, along) * mix(1.0, 0.6, smoothstep(0.95, 1.5, along));
	offset += spine * torso * body.w * 0.029 * lift;
	float out_ = dot(p - chest, u_across);
	float far = abs(out_) / max(u_width, 1.0);
	float ribs = bell(dot(p - chest, vec2(u_across.y, -u_across.x)) / torso / 0.32);
	float wide = min(far, 1.0) * (1.0 - smoothstep(1.0, 2.2, far)) * sign(out_);
	offset += u_across * u_width * wide * ribs * body.w * 0.024;
	return atMost(offset, torso * 0.2);
}

// 0 on an eye and the cheek below it, 1 away from them. The hair next to them must not drag them along,
// however strong the wind is
float awayFrom(vec2 p, vec4 corners) {
	vec2 line_ = corners.zw - corners.xy;
	float width = length(line_);
	if (width < 1.0) return 1.0;
	vec2 right = line_ / width;
	vec2 from = p - (corners.xy + corners.zw) * 0.5;
	float down = dot(from, vec2(-right.y, right.x));
	vec2 far = vec2(dot(from, right), down * (down > 0.0 ? 0.6 : 1.2)) / width;
	return smoothstep(0.6, 1.6, length(far));
}

vec2 hairOffset(vec2 p, vec4 mask) {
	float torso = max(length(u_chest.zw - u_legs.zw), 1.0);
	float down = length(p - u_hair.xy) / max(u_hair.z, 1.0);
	float loose = mask.r * awayFrom(p, u_corners1) * awayFrom(p, u_corners2) * pow(smoothstep(0.15, 1.1, down), 1.3);
	float push = u_strength.z * u_wind.x;
	float ripple = u_strength.z * u_strength.w * u_wind.y;
	// Neighbouring strands are a little ahead or behind
	vec2 q = p / torso;
	float strand = sin(q.x * 11.0 + 1.6 * sin(q.y * 6.0)) + 0.5 * sin(q.x * 23.0 - q.y * 4.0);
	// In high waves they move together, otherwise they would go through each other
	strand /= max(ripple, 1.0);
	ripple /= sqrt(1.0 + ripple * ripple / 12.0);
	float wave = 0.62 * sin(u_wind.z - down * 3.2 + strand * 0.8) + 0.38 * sin(u_wind.w - down * 5.5 + strand * 1.7);
	float rise = sin(u_wind.z * 0.8 - down * 2.4 + strand + 1.3);
	vec2 blown = vec2(push * 0.024 + ripple * 0.016 * wave, ripple * 0.005 * rise - abs(push) * 0.006);
	// The further it is blown, the more it resists. Next to skin early, so that it does not drag it along
	float most = mix(0.075, 0.03, mask.b);
	return torso * loose * blown / sqrt(1.0 + dot(blown, blown) / (most * most));
}

// 0 at the corners of the eye, 1 at its highest or lowest point "top"
float arch(float x, float top) {
	float away = (x - top) / (x < top ? top : 1.0 - top);
	return max(1.0 - away * away, 0.0);
}

// Puts the closed lid over the picture
vec4 blink(vec4 color, vec2 p, vec4 corners, vec4 lids, vec3 aboveA, vec3 aboveB, vec3 aboveC, vec3 belowA, vec3 belowB, vec3 belowC, float closed) {
	vec2 line_ = corners.zw - corners.xy;
	float width = length(line_);
	if (width < 1.0 || closed <= 0.0) return color;
	vec2 right = line_ / width;
	vec2 down = vec2(-right.y, right.x);
	float x = dot(p - corners.xy, right) / width;
	if (x <= 0.0 || x >= 1.0) return color;
	float y = dot(p - corners.xy, down);
	vec2 high = lids.xy - corners.xy;
	vec2 low = lids.zw - corners.xy;
	float top = dot(high, down) * arch(x, clamp(dot(high, right) / width, 0.2, 0.8));
	float bottom = dot(low, down) * arch(x, clamp(dot(low, right) / width, 0.2, 0.8));
	float open = max(bottom - top, 0.001);
	float whole = max(dot(low - high, down), 1.0);
	float lash = open * u_lash;

	// The lashes slide down and become a little thinner
	float thin = mix(1.0, 0.72, closed);
	float edge = mix(top, bottom - lash * thin * 0.62, closed);
	float below_ = edge + lash * thin;
	float soft = 0.8;

	// Skin from above the old lashes to the new ones. Fades in, and towards the corners
	float reach = max(whole, width * 0.35) * 0.27;
	float skin = smoothstep(top - reach, top - reach * 0.45, y) * (1.0 - smoothstep(edge - soft, edge + soft, y));
	skin *= smoothstep(0.0, 0.25, closed) * smoothstep(0.0, 0.06, x) * smoothstep(0.0, 0.06, 1.0 - x);
	float depth = saturate((y - top + reach) / (whole + reach));
	float second = smoothstep(0.1, 0.5, x);
	float third = smoothstep(0.5, 0.9, x);
	vec3 above = mix(mix(aboveA, aboveB, second), aboveC, third);
	vec3 below = mix(mix(belowA, belowB, second), belowC, third);
	// The lid is the skin above the eye, pulled down
	vec3 lid = mix(above, below, depth * 0.4) * mix(1.0, 0.93, smoothstep(0.35, 1.0, (y - top) / max(edge - top, 1.0)));
	// Above the eye there is skin already, only single lashes have to go
	float other = smoothstep(0.03, 0.12, length(color.rgb - lid));
	color.rgb = mix(color.rgb, lid, skin * max(other, smoothstep(top - soft, top + soft * 2.0, y)));

	vec2 from = p + down * (top + (y - edge) / thin - y);
	float band = smoothstep(edge - soft, edge + soft, y) * (1.0 - smoothstep(below_ - soft, below_ + soft, y));
	vec4 lashes = picture(from);
	float hidden = smoothstep(0.3, 0.7, texSample2D(g_Texture1, from / u_size).g);
	lashes.rgb = mix(lashes.rgb, vec3(0.05, 0.04, 0.05), hidden);
	// Nothing of the eye shines through at the lower edge of the lashes
	float light = dot(lashes.rgb, vec3(0.3, 0.6, 0.1));
	lashes.rgb = mix(lashes.rgb, vec3(0.05, 0.04, 0.05), closed * smoothstep(0.2, 0.45, light) * smoothstep(0.35, 0.6, (y - edge) / max(lash * thin, 0.001)));
	color.rgb = mix(color.rgb, lashes.rgb, band * smoothstep(0.0, 0.08, closed));
	return color;
}

// Nothing moves further than the empty edge around the picture. Where the picture cuts through the
// character, it stands still at that edge, so that no gap opens.
vec2 inside(vec2 p, vec2 offset) {
	vec2 low = mix(p + vec2(u_room, u_room), p * 0.3, u_cut.xy);
	vec2 high = mix(u_size - p + vec2(u_room, u_room), (u_size - p) * 0.3, u_cut.zw);
	vec2 part = offset / max(0.9 * min(low, high), vec2(0.01, 0.01));
	part *= part;
	return offset / pow(vec2(1.0, 1.0) + part * part, vec2(0.25, 0.25));
}

void main() {
	vec2 p = v_TexCoord * (u_size + 2.0 * vec2(u_room, u_room)) - vec2(u_room, u_room);
	vec2 offset = bodyOffset(p);
	vec2 still = p - offset;
	offset += hairOffset(still, texSample2D(g_Texture1, still / u_size));
	p -= inside(p, offset);
	vec4 color = picture(p);
	if (u_blink > 0.0) {
		// Hair stays in front of the eyes
		float front = smoothstep(0.3, 0.7, texSample2D(g_Texture1, p / u_size).g);
		vec4 eyes = blink(color, p, u_corners1, u_lids1, u_above1a, u_above1b, u_above1c, u_below1a, u_below1b, u_below1c, u_blink);
		eyes = blink(eyes, p, u_corners2, u_lids2, u_above2a, u_above2b, u_above2c, u_below2a, u_below2b, u_below2c, u_blink);
		color.rgb = mix(eyes.rgb, color.rgb, front);
	}
	gl_FragColor = color;
}
