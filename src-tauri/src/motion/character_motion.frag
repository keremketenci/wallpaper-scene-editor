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
// The face around the eyes without them. Transparent where hair is in front of it
uniform sampler2D g_Texture2; // {"label":"Face without eyes","default":"util/black"}
// Left, top, width and height of that part of the picture
uniform vec4 u_face; // {"material":"face","label":"Place of the face","default":"0 0 1 1"}
// Color of the lashes, and their upper and lower edge at both corners
uniform vec3 u_ink1; // {"material":"ink1","label":"Lashes of eye 1","default":"0 0 0"}
uniform vec4 u_ends1; // {"material":"ends1","label":"Ends of the lashes of eye 1","default":"0 0 0 0"}
uniform vec3 u_ink2; // {"material":"ink2","label":"Lashes of eye 2","default":"0 0 0"}
uniform vec4 u_ends2; // {"material":"ends2","label":"Ends of the lashes of eye 2","default":"0 0 0 0"}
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

// The same for a single value
float upTo(float x, float most) {
	float part = x / most;
	part *= part;
	return x / pow(1.0 + part * part, 0.25);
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
	// Lungs get only so large, and a neck bends only so far
	float air = upTo(body.w, 3.0);
	float head = upTo(body.z, 3.0);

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
	// Less further away: a raised elbow or a hand next to the head is not part of it
	turn /= 1.0 + dot(fromNeck, fromNeck) / (torso * torso * 0.64);
	offset += vec2(-fromNeck.y, fromNeck.x) * head * 0.04 * turn;

	// Breathing in lifts the shoulders and what is on them and widens the rib cage
	float lift = smoothstep(0.05, 0.8, along) * mix(1.0, 0.6, smoothstep(0.95, 1.5, along));
	offset += spine * torso * air * 0.029 * lift;
	float out_ = dot(p - chest, u_across);
	float far = abs(out_) / max(u_width, 1.0);
	float ribs = bell(dot(p - chest, vec2(u_across.y, -u_across.x)) / torso / 0.32);
	float wide = min(far, 1.0) * (1.0 - smoothstep(1.0, 2.2, far)) * sign(out_);
	offset += u_across * u_width * wide * ribs * air * 0.024;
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
	vec2 blown = vec2(push * 0.025 + ripple * 0.0165 * wave, ripple * 0.005 * rise - abs(push) * 0.006);
	// The further it is blown, the more it resists. Next to skin early, so that it does not drag it along
	float most = mix(0.062, 0.026, mask.b);
	return torso * loose * blown / sqrt(1.0 + dot(blown, blown) / (most * most));
}

// 0 at the corners of the eye, 1 at its highest or lowest point "top"
float arch(float x, float top) {
	float away = (x - top) / (x < top ? top : 1.0 - top);
	return max(1.0 - away * away, 0.0);
}

// Puts the closed lid over the picture
vec4 blink(vec4 color, vec2 p, vec4 corners, vec4 lids, vec4 ends, vec3 ink, float closed) {
	vec2 line_ = corners.zw - corners.xy;
	float width = length(line_);
	if (width < 1.0 || closed <= 0.0) return color;
	vec2 right = line_ / width;
	vec2 down = vec2(-right.y, right.x);
	float x = dot(p - corners.xy, right) / width;
	float y = dot(p - corners.xy, down);
	if (x <= -0.2 || x >= 1.2 || abs(y) > width) return color;
	vec2 high = lids.xy - corners.xy;
	vec2 low = lids.zw - corners.xy;
	float top = dot(high, down) * arch(x, clamp(dot(high, right) / width, 0.2, 0.8));
	float bottom = dot(low, down) * arch(x, clamp(dot(low, right) / width, 0.2, 0.8));
	float shut = dot(low, down) * arch(x, clamp(dot(low, right) / width, 0.38, 0.62));

	// The lashes slide down and become a little thinner. At the corners they join what is left of them there
	float lash = max(bottom - top, 0.0) * u_lash * mix(1.0, 0.72, closed);
	float left_ = 1.0 - smoothstep(0.0, 0.4, x);
	float right_ = smoothstep(0.6, 1.0, x);
	float edge = mix(top, shut - lash * 0.62, closed);
	float upper = edge + ends.x * left_ + ends.z * right_;
	float lower = edge + lash + ends.y * left_ + ends.w * right_;
	float soft = 0.8;

	// The skin follows them. In the end nothing of the eye is left, also not below them
	vec4 lid = texSample2D(g_Texture2, (p - u_face.xy) / u_face.zw);
	// Hair stays in front of the lashes
	float front = smoothstep(0.1, 0.9, (1.0 - lid.a) * 2.0);
	float skin = smoothstep(0.0, 0.2, closed) * (1.0 - smoothstep(upper - soft, upper + soft, y));
	skin = max(skin, smoothstep(0.8, 1.0, closed));
	// Rounder towards the lashes
	float round_ = smoothstep(0.3, 1.0, (y - top) / max(upper - top, 1.0)) * (1.0 - smoothstep(upper, lower + 1.0, y));
	lid.rgb *= 1.0 - 0.06 * round_ * (1.0 - front);
	color.rgb = mix(color.rgb, lid.rgb, skin);
	float band = smoothstep(upper - soft, upper + soft, y) * (1.0 - smoothstep(lower - soft, lower + soft, y));
	band *= smoothstep(0.0, 1.5, lower - upper) * smoothstep(-0.01, 0.01, x) * smoothstep(-0.01, 0.01, 1.0 - x) * smoothstep(0.0, 0.1, closed) * (1.0 - front);
	color.rgb = mix(color.rgb, ink, band);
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
		color = blink(color, p, u_corners1, u_lids1, u_ends1, u_ink1, u_blink);
		color = blink(color, p, u_corners2, u_lids2, u_ends2, u_ink2, u_blink);
	}
	gl_FragColor = color;
}
