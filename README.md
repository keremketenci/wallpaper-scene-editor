# Wallpaper Scene Editor
A program for Windows that edits Scene wallpapers of [Wallpaper Engine](https://www.wallpaperengine.io/) without the Wallpaper Engine editor. English and Turkish. Not made by or connected with Wallpaper Engine.

**Early version.** So far it does one thing: it makes and manages wallpapers with selectable characters, and with a clock, a media display and other things around them.

- [What it can do](#what-it-can-do)
- [Which wallpapers work](#which-wallpapers-work)
- [Getting it](#getting-it)
- [Several wallpapers](#several-wallpapers)
- [Adding a picture](#adding-a-picture)
- [Changing existing characters](#changing-existing-characters)
- [Characters that move](#characters-that-move)
- [Clock, heart and media display](#clock-heart-and-media-display)
- [Photo for the Windows desktop](#photo-for-the-windows-desktop)
- [Good pictures](#good-pictures)
- [For developers](#for-developers)

## What it can do
- Show all wallpapers of a folder, open one of them, and make new ones
- Remove the background of a picture and add it to the wallpaper as a new character, pose or version
- Clean up a cutout by hand with a brush
- Move and resize characters on a small copy of the screen, with a grid that snaps to the middle
- Add a cigarette, with smoke at its tip
- Take off what a character wears, such as a blindfold or a headband, and put it on again with a switch in Wallpaper Engine
- Make characters move: breathing, a slight sway, hair in the wind and blinking
- Move and resize characters and cigarettes in Wallpaper Engine too, separately for every picture
- Let Wallpaper Engine show another character every hour, every day or at every start, or none at all
- Arrange the clock, the media display and the heart with the mouse, and set the look of everything on the screen
- Rename and remove characters, and bring back removed ones and pictures from before an edit
- Save photos of a character on any background color, for the Windows desktop, and change them later

Before every change `scene.json` and `project.json` are copied to `backups`, which keeps the newest 30. Only the parts that belong to the changed character are written, so changes made in the Wallpaper Engine editor stay.

## Which wallpapers work
Wallpapers that were made with this program, or that are set up in the same way. They all are in one folder:
```
my-wallpapers/            the folder to choose in the program
  first-wallpaper/
    wallpaper/            the Scene project: project.json, scene.json, materials, models
    characters/           the program keeps every picture with its steps here
    inbox/                put new pictures here
    backups/              made by the program
    photos/               made by the program, photos for the Windows desktop
  second-wallpaper/
    ...
```
- The scene is 1920x1080. A larger one is the same scene in a group `Screen` that is enlarged; its scripts keep counting in 1920x1080 (`src-tauri/src/sizes.rs`). On an ultrawide screen Wallpaper Engine would cut off its top and bottom. The script of the layer "Characters" (`characters_position.js`) shows it smaller there, so all of its height can be seen, and the clock, the media display, the heart, the audio bars and the mouse trail use the whole width. Only a character whose picture reaches a side of the scene is still cut off at the top and bottom, otherwise its end would be seen. Older wallpapers get this for the character whenever something is saved, and for the other parts when it is saved on the page **Display**.
- `project.json` has a combo property called `charactername`. The program fills it, and adds the ones for the versions and poses. Wallpapers of version 1.14 or older have a property `character` instead and are converted with the next change that is saved.
- The property that shows the heart is called `heart`. Until version 2.4.0 it was `audioresponsiveheart`, and its category **Audio Responsive Heart**. The next change that is saved renames both. Whoever switched the heart on or off in Wallpaper Engine has to do it once again.
- Smoke is optional. It needs a layer with the scripts of this program and is skipped without one.

Wallpapers from the Workshop that are not set up like this cannot be opened yet. Video, web and application wallpapers do not work.

Wallpaper Engine prepares textures only for projects inside its own `projects\myprojects` folder. The program links new wallpapers from there (a junction, nothing is copied). For others the list shows **Not in Wallpaper Engine** with a button that does the same.

## Getting it
Download it from the [releases](https://github.com/keremketenci/wallpaper-scene-editor/releases):
- `...-setup.exe` installs it and can update itself.
- `...-portable.zip` runs without installing and keeps its settings in a `data` folder next to it. It can update itself too: unpack it into a folder you can write to.

Windows may warn about an unknown publisher, because the program has no paid certificate.

At the first start, choose the folder with your wallpapers. An empty one is fine. It is remembered.

### Real-ESRGAN
New pictures are enlarged to four times their size. [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN), a free program by other authors, keeps them sharp. Pictures that are large enough already are used as they are. It is not part of the setup: at the first start the program offers to download it (45 MB, from the project's GitHub release) and puts it into the folder `Real-ESRGAN` next to itself. Uninstalling removes it too.

It needs a graphics card with Vulkan. You can skip it: pictures can still be added, but look a bit softer. The **Download** button stays on the **Add a picture** page and in the settings.

## Several wallpapers
The program starts with a list of the wallpapers in the folder. Click one to edit it, and **My wallpapers** at the top left to go back.

**New wallpaper** makes another one, starting with:
- **Character Stage**: a clock, a media display, a heart that beats with the bass, audio bars and a mouse trail, all with their own settings in Wallpaper Engine. You only add your character.
- **Nothing**: only a background color, which can be changed in Wallpaper Engine.
- **Another wallpaper without its characters**: everything else is copied, for example the clock, the media display and the settings. If it is based on somebody else's work, ask them before you publish the copy.

It appears in Wallpaper Engine under **Installed**. If it does not, restart Wallpaper Engine.

**Resolution** is the size of the scene: 1920x1080, 2560x1440 or 3840x2160. All of them look the same and are sharp on every screen. It only decides which resolution filter of the Workshop finds the wallpaper. The list shows it next to the name.

The gear next to a wallpaper opens its settings. **Change resolution** changes it afterwards. Everything else stays as it is, also its page on the Workshop: that gets the new resolution with the next update.

**Keep this one and make a copy** leaves it alone and makes a second wallpaper with the same name, characters and settings, so both can be published. Its folder gets `-2k`, `-4k` or `-1k` at the end. It is on its own afterwards: later changes are not carried over. Removed characters and backups are not copied.

## Adding a picture
1. Drop the picture onto the window, on any page, or put it into the `inbox` folder.
2. Say what it is:

   | Field | Meaning | Example |
   |---|---|---|
   | Character | Who it is | `Alice` |
   | Pose | How the character stands or sits | `Sitting` |
   | Version | What is different from other pictures of the same pose | `Original`, `Red dress` |

   A new version with the same proportions is placed on exactly the same spot, so the character does not jump when you switch.
   The list of poses only has those of this character. The switch at its end adds the poses of all others; a new character has none yet, so they are listed right away. The list of versions has the names used for other characters too, so that you can pick `White bikini` again instead of typing it.
3. Check the size. It is recognized from the picture and only decides where the character starts on the screen: with the whole body from the upper to the lower edge, with the legs running out at the bottom, or as wide as the screen. The character is cut out equally well with each.
4. Press **Cut out** (about 15 seconds). For a picture that is already transparent the button is called **Continue**: nothing is cut out, it is only enlarged with AI if it is small. That can be switched off. You see the wallpaper the way it will look.

   The program recognizes whether a picture is transparent. If it is wrong, choose **transparent** or **not transparent** right above the button, before or after cutting out.
5. Check and adjust:
   - Drag the character to move it, use the mouse wheel for the size. **Fit** makes it as large as possible with all of it on the screen, in the middle.
   - **Yellow background** shows leftovers of the old background.
   - Many leftovers: move **Remove background** to the right. Holes in the character: to the left.
   - **Remove shadows on the floor** clears the dark shadow under the character. Untick it if it takes away black clothes or hair.
   - A few small leftovers or holes: **Clean up by hand**, with **Erase** and **Bring back**. The size of the brush changes with the keys **[** and **]** or with Ctrl and the mouse wheel, **E** erases, **B** brings back, Ctrl+Z takes back the last change. The ring around the pointer is red with a minus while it erases, and has a plus while it paints; zoomed in, the smallest brush changes a single pixel. **Original** shows the picture as it was, beside the result or pale behind it, so you can see what belongs to the character.
6. If you like, add a cigarette, see below.
7. Press **Add to the wallpaper**. In Wallpaper Engine, click another wallpaper and then this one again.

### Cigarette
**Add a cigarette…** is below the new picture, and among the **Accessories** of existing characters on the page **Characters**:
- **Cigarette**: click the mouth to put it there. Drag it to move it, drag the burning tip to turn and resize it, or use the sliders. Zoom with the mouse wheel, the right mouse button moves the view. The smoke starts at the tip. **Move** opens this again later.
- **Only smoke**: for pictures that already have a cigarette. Click its burning tip.

The switch sets whether the cigarette is on by default; in Wallpaper Engine it can still be switched on and off. The trash can takes it out, then Wallpaper Engine has no settings for it either. **Smoke opacity** sets how strong the smoke is by default; in Wallpaper Engine it is **Cigarette smoke opacity**, for each version on its own. Smoke needs a wallpaper with a smoke layer.

## Changing existing characters
On the page **Characters**, click a character on the left to see its poses. Nothing changes in the wallpaper until you save; **Undo** or Ctrl+Z takes back one change after the other. It is the same on **Add a picture**, **Motion**, **Display** and **Photo**.
- **Move or resize**: drag the character or use the mouse wheel. The arrow keys move it by one pixel of the screen, with Shift by ten, so it can go to the side without changing its height. The orange line is the middle of the screen, the blue one the middle of the character. Close to each other they snap together and turn green. **Squares** makes the grid finer or coarser.
- **Rename**: **Name of the version** is the one in the list on the left, such as `Original`. Its folder, its motion and its photos follow, and its settings in Wallpaper Engine stay. If you had picked that version there yourself, pick it once again. The old name is free for another picture of the same pose then. **Name in "Change automatically"** follows too, unless you typed your own.
- **Edit the picture**: clean up by hand or cut it out again. The picture from before is kept, for the last 30 edits.
- **Accessories**: what can be taken off, see below.
- **Cigarette**: among the accessories. Add, move or remove it, or have it off by default, see above.
- **Default**: **Make it the default character** decides who is there when somebody uses the wallpaper for the first time. It has a filled star in the list. **Start … with this version** does the same for one character: that version appears when the character is picked in Wallpaper Engine, and has an empty star. What was already picked there stays; "Reset" below its settings brings back the defaults.
- **Remove**: takes the character out of the wallpaper. The last 30 removed ones are kept.
- **Bring something back**: the list of both. A removed character returns to its place with its cigarette, its motion and the settings Wallpaper Engine remembers for it. An edited one gets its earlier picture and cigarette again, and the picture of now moves into the list, so you can switch back. All of it is in the folder `characters/_removed`. To keep something forever, copy its folder somewhere else.

### Accessories
A blindfold, a headband or a mole can get a switch of its own. One picture does not show what is behind a blindfold, so the program compares two:
1. Have the AI remove just that one thing. Give it the picture of the character and say that nothing else may change: same face, same hair, same pose, same colors, same size of the image and the same background.
2. On the page **Characters**, click the character and then **Add an accessory**. Choose the picture from the AI, or another version of the same pose that does not have it, or that has it.
3. What differs is yellow. The part below the pointer lights up; click the parts that belong to the accessory, they become green. If it consists of several, such as a string and a pendant, click each one or drag over them. If the program missed something, paint by hand: with **Only what differs** it is enough to paint roughly, without it exactly what you paint is taken. Only what is green gets into the result, so whatever should not be there, such as a shadow, can be erased.
4. **Result** changes while you paint, and is exactly what would be saved: this version with the accessory, or without it if this picture has it. **Original**, **Painting** and **Result** can each be shown or hidden, they zoom and move together, and you can paint on all of them.
5. Give it a name and save it.

The switch in the list sets whether an accessory is on by default. **Move** lets you drag it on the picture and change its size. **Edit area** opens what you painted again: paint more or erase some of it, or choose another second picture. The accessory keeps its place, its size and its settings in Wallpaper Engine. If its second picture is not there anymore, you can still erase some of it; to add more, choose a second picture again. Something that lies under the hair was cut along the strands, so it only looks right near its place. Accessories move together with the character, and while something covers the eyes they do not blink. An accessory in front of another one, such as sunglasses on a headband, stays as it is on the two pictures.

If accessories overlap, the upper one in the list lies over the ones below it. The arrows on each one change that, the picture shows it at once. A new one lies over all others. The order of the switches in Wallpaper Engine stays the same.

**Copy to other versions…** on an accessory puts it on other versions, too, without painting it again. Choose as many as you like; versions of the same pose are listed, those of the same character first. Its spot is looked for on each picture. If a version was already drawn with it, it can be taken off there from then on. If it already has one with the same name, that one is replaced but stays on or off by default as it was. The cigarette has the same button: it goes into the mouth of the other versions, unless their picture was drawn with one. **Take the copy back** undoes all of it at once, as long as none of those versions was changed since.

Do not change a wallpaper here and in the Wallpaper Engine editor at the same time. The one that saves last would undo the other's changes.

### In Wallpaper Engine
Every picture has its own settings there, shown while it is chosen. **Character**, **Version** and **Pose** are three lists: the second one has only the versions of the chosen character, the third one only the poses that exist in that version. Below them are:
- **Position X**, **Position Y** and **Size**. When the size changes, the top of the picture stays where it is, so a smaller character shows its feet.
- **Accessories**, all below one line with this name:
  - A switch for each one the character has, and a color for those that can have another one.
  - **Cigarette**, if the character has one: on or off, **position X**, **Y**, **size** and **angle**. A higher angle points further up. If the cigarette is part of the picture, there is only the switch, and it is on at first.

Positions go from -100 to 100. At the ends, only an edge of the character is left on the screen; at 100, **Position Y** shows the feet, whatever the size. A cigarette reaches every edge of the picture. For small steps, click the handle of the slider and use the arrow keys, or click the number and type it.

What is set in the program is the default: position 0 and size 1. Wallpaper Engine remembers its own changes for every picture. Photos do not follow them. Wallpapers made with an older version get these settings with the next change that is saved in the program.

The background color has the category **Background** above the one of the characters.

**Remove character** above the lists hides the character with its cigarette and smoke. The background, the clock and everything else stay. Switch it off again and the character from before is back, with all its settings.

### Another character by itself
With two or more characters there is **Change automatically** below **Remove character** in Wallpaper Engine. It is off at first, and the rest is only shown while it is on.
- **Change automatically**: every 10 or 30 minutes, every hour, every 3 hours, every day, or at every start. The old one fades out and the new one fades in.
- **Random order**: everyone has a turn before somebody comes again. Off: in the order of the list.
- Below that, every character can be left out.

To see a certain one in between, or to change its position, pick it in the lists. It stays until the next change. With **Remove character** nobody comes until you switch it off. All of its own settings are used whenever a character is shown.

## Characters that move
On the page **Motion** a still picture learns to breathe, sway a little, blink and move its hair. The program finds the body, the eyes and the hair by itself, in every pose, and you only correct what does not fit. Nothing changes until you press **Save changes**.

For this it needs three small neural networks. The page offers to download them (103 MB) into the folder `Motion Models` next to the program, uninstalling removes them too. They run on this PC, also without internet, and no picture is sent anywhere. Without them you can put every point yourself.

1. Pick a version and turn on **This character moves**. Everything is looked for, which takes a second, and the strength fits the pose: the legs rest while a character sits, lies or is seen from behind, and a close-up moves less. If something is not sure, for example an eye that is hidden by the hair, the program says where to have a look. **Find the body automatically** looks again for only that part, or for the eyes or the hair while these are chosen above the picture. Your strength and speed stay.
2. Press **Play**, and **Close the eyes** under **Eyes**. If it looks right, save it. **Undo** or Ctrl+Z takes back every change, one after the other, also after saving.

**Set up all that never moved** does this for all of them at once. It is there while a character without motion is picked, and characters that were set up already do not change.

To correct something, use **Guide** next to the picture: a drawing shows where each point belongs. The points on the picture have the same numbers, the one you drag is marked, and the mouse wheel zooms into the drawing. An **i** next to a heading explains it.

- **Body**: drag the points to the neck, the chest, the waist and to what stays in place: the feet, the seat, or the lower edge of a picture that is cut off. The line across the chest reaches from side to side: drag its end to make it wider or to tilt it. A spot that is not on the picture, like the waist in a close-up, goes where it would be, below the picture. The body moves along this line and bends at its points. Three more points are only needed for some poses and are turned on and off at **Joints**: **Top of the neck** for a neck that leans to one side, **Hips** and **Knees** for legs that can be seen.
- **Eyes**: turn on **Blinking** and put four points on each open eye: both corners, the highest point of the upper lashes and the lowest point of the eye. The line around the eye should follow both lids. **Close the eyes** shows how it looks closed. The lid gets the color of the skin around the eye. For a face from the side choose **One eye**.
- **Hair**: turn on **Hair in the wind**, paint over the loose hair and put the point where it starts. **Move point** puts the brush away, so that the point can be dragged. If the hair is hard to see, use **Yellow background** or another color of the paint. The further away from it, the more the hair moves. **Only similar colors** keeps a wide brush away from the face and the eyes: keep the middle of the brush on the hair, it learns lighter and darker parts on its way. For a strand in front of an eye, start on that strand, inside of the eye. Ribbons and other loose things can be painted too. Hair in front of an eye stays there when it blinks.

**Play** shows all of it as it will look in Wallpaper Engine. Every part has its own strength and speed, blinking also the time between two blinks, and the hair how much of its movement are waves.

Everything can be changed later: the page opens with the points, the painted hair and the sliders as they were saved. Turning a character's motion off keeps them too.

A new version of the same pose takes all of this over. An AI never draws a pose twice on exactly the same spots, so the program looks for the face, the eyes and the body on the new picture, also if it has another size or was cut out differently. For versions that are already there, turning motion on starts with what another version of the pose has. Look at the eyes once with **Close the eyes**.

What you changed on one version can go to others, too: **Copy the body to others…**, or the eyes, or the hair, whichever is open. Only that part is copied, to the versions you choose, with its points, the painted hair, and how strong and fast it moves; everything else stays as it is there. Versions of other characters are listed as well if their pose has the same name: how close it gets depends on how much the pictures are alike, so have a look at the points. **Take the copy back** undoes it.

The movement belongs to the character: it comes along when the character is moved or resized, here or in Wallpaper Engine. A cigarette and its smoke follow the mouth. The clock and everything else stand still, and photos show the character without motion.

In Wallpaper Engine there is the category **Character Motion**. It is shown while a character that moves is chosen, or while they change automatically:

| Setting | Can be changed |
|---|---|
| **Character motion** | Everything on or off |
| **Blinking**, **Hair in the wind**, **Body sway**, **Legs and hips**, **Breathing** | Each on or off |
| **Body rhythm** | As set for the character, random, or steady: sway, legs and breathing never rest |
| **Fine-tune** | Pick one of the parts, then its sliders are shown: strength and speed, for the hair also the waves, for blinking the time between blinks |

What is set in the program is the default: 1 leaves it as it is, 2 is twice as much. With everything at its highest value the movement ends where the character would be distorted: next to skin the hair moves less, and the eyes stay in place. Wallpapers from version 1.10 or older get this and the shorter list with the next change.

It works best with a front or slightly turned view and with eyes that are clearly open. Parts of the body do not move on their own, an arm only moves along with the body.

## Clock, heart and media display
The page **Display** shows the screen as the wallpaper will look, with the character you pick on the left. On it are the date and time, the media display, the heart, the audio bars, the mouse trail and the background color, if the wallpaper has them (the start **Character Stage** has all).
- **Move**: click the clock, the heart or the media display and drag it. With the grid it jumps to the middle of the screen and of the other parts, a green line shows when. The arrow keys move it by one pixel, with Shift by ten. **Position X** and **Position Y** do the same with numbers: at 0 and 100 the part touches the edges of the screen, 0 is on the left and at the bottom. It cannot leave the screen.
- **Size**: pull a corner, turn the mouse wheel, or use the slider.
- **Look**: opacity, color, style, language, in front of the character or behind it, and so on. The switch at the top shows or hides the part.

Nothing changes until you press **Save changes**. What you save is the normal look of the wallpaper, and all of it can still be changed in Wallpaper Engine on top:
- A setting you changed in Wallpaper Engine stays the way it is there until you reset it.
- The place is one of these settings. In Wallpaper Engine set it with **Position X** and **Position Y**. It can no longer be dragged on the desktop: Wallpaper Engine often forgot such a place when the computer restarted.

**Mouse reaction** gives the wallpaper some depth: the character moves a little away from the mouse, with its cigarette and smoke. It is off at first, and has a strength and a speed. In Wallpaper Engine it is the category **Mouse Reaction**. A picture that is cut off at an edge of the screen never moves so far that its end can be seen.

**Beats with the music** lets the heart beat with the bass. Without it the heart stays still. In Wallpaper Engine it is **Audio responsive** in the category of the heart.

**Color mode** of the media display: **From the song** takes the colors of the album cover, **Fixed color** always shows the color you pick. On a bright color the text turns dark. The look **Minimal** has no card, so its text gets the color. In Wallpaper Engine both are in the category **Media Display**.

The media display gets wider with a long title. At the edge of the screen that side stays where it is. The songs, the audio bars and the mouse trail in the preview are only examples.

Wallpapers from older versions get the settings they do not have yet, such as **Opacity**, **Mouse Reaction** and **Color mode**, with the first change on this page. A script or shader that was changed in the Wallpaper Engine editor is left alone; that part then cannot be moved here.

## Photo for the Windows desktop
Wallpaper Engine shows the wallpaper only while it is running. On the page **Photo** you make a still picture of it for the rest of the time:
1. Pick the character and the background color. Colors can be picked with the mouse, taken from the screen, or pasted as `#7a2038` or `122, 32, 56`. You see the photo the way it will be saved: only the character and the background, without clock, media display and smoke.
2. If you like, move or resize the character, with the same grid and buttons as on the page **Characters**. This changes only the photo, not the wallpaper, and the grid is not saved.
3. Press **Save photo**, then **Show in folder**.
4. Right-click the photo and choose **Set as desktop background**.

Saved photos are listed below the preview. Click one to change it: the character is where it was, on the same color. **Save changes** replaces the photo, **Save as new** keeps the old one too. For the same character in the middle and further left at the same height: save it in the middle, move it with the arrow keys, save again.

Photos are PNG files in the folder `photos` of the wallpaper. The size fits your screen; 1920x1080, 2560x1440 and 3840x2160 can be chosen. The color and the position are part of the file name, for example `..._7a2038_left120_y540_zoom45.2_1920x1080.png`, so photos with the character in the middle and further left are kept next to each other. When a photo is changed its name follows, unless you renamed the file. Apart from that, only saving exactly the same again replaces a photo. If the photo is your desktop background, set it again after a change, Windows keeps a copy of the old one.

## Good pictures
| Background | Result |
|---|---|
| Really transparent (PNG) | Best |
| Flat dark green, RGB(22, 33, 29) | Very good. Avoid dark green clothes |
| Another flat color | Works if the character does not contain that color |
| Floor or other objects | Leftovers are likely |
| Scenery, or a painted gray checkerboard | Does not work |

Nothing should be cut off at the top, left or right. Use the highest resolution you can get.

## For developers
Made with Tauri 2: a Rust backend and a React/TypeScript window, started from my [tauri-react-ts template](https://github.com/keremketenci/project-templates).

Needs Node.js, Rust (`rustup`) and the Microsoft C++ Build Tools.
```bash
npm install          # once
npm run tauri dev    # starts it from the source, changes appear at once
npm run app          # builds the portable program into "portable"

cd src-tauri
cargo test
cargo clippy --all-targets
```

| Path | What it does |
|---|---|
| `src-tauri/src/cutout.rs` | Finds and removes the background, brush lines, automatic position |
| `src-tauri/src/enlarger.rs` | Real-ESRGAN: download, check, start |
| `src-tauri/windows/hooks.nsh` | Removes the downloads when the program is uninstalled |
| `src-tauri/src/items.rs`, `items/` | Items such as the cigarette: their pictures, and drawing them into a picture |
| `src-tauri/src/mask.rs` | Black and white masks used for that |
| `src-tauri/src/project.rs` | `scene.json`, `project.json` and the files of the characters. Together with `motion.rs`, `display.rs` and `removed.rs` the only place that changes them |
| `src-tauri/src/removed.rs` | Brings back removed characters and pictures from before an edit |
| `src-tauri/src/align.rs` | Finds the face, the eyes and the body on another version of a pose |
| `src-tauri/src/motion.rs`, `motion/` | Moving characters: `motion.json`, the mask, the effect with its script and settings |
| `src-tauri/src/copying.rs` | Copies the body, the eyes, the hair, an accessory or the cigarette to other versions, and takes that back |
| `src-tauri/src/find.rs` | Finds the body, the eyes and the hair on a picture |
| `src-tauri/src/models.rs` | The neural networks for that: download, check, load |
| `src-tauri/src/choose.rs` | "Remove character", "Character", "Version" and "Pose", and moving older wallpapers to them |
| `src-tauri/src/change.rs` | "Change automatically" in Wallpaper Engine |
| `src-tauri/src/accessories/things.rs` | Splits what differs between two pictures into things: a necklace, a strap, a top |
| `src-tauri/src/accessories/redo.rs` | Opens an accessory again to paint more or less of it, and puts the new one in its place |
| `src-tauri/src/accessories/copy.rs` | Puts an accessory on the same spot of another version |
| `src-tauri/src/display.rs` | Clock, media display, heart, audio bars and mouse trail: their settings and places |
| `src-tauri/src/photos.rs` | Photos: saving, listing and opening them |
| `src-tauri/src/library.rs` | The folder with the wallpapers: list, new ones, links into Wallpaper Engine |
| `src-tauri/src/portable.rs`, `portable_update.rs` | The portable program: its `data` folder and its updates |
| `src-tauri/src/templates.rs`, `templates/` | What a new wallpaper can start with: `empty` and `character-stage` |
| `src-tauri/src/commands.rs` | What the window can ask for, and the pictures shown in it |
| `src-tauri/src/loading.rs` | Only the shown character is loaded: its layers are in a script |
| `src-tauri/src/scripts/` | Scripts that are written into the wallpaper (position, size, smoke, cigarette, automatic change) |
| `src-tauri/examples/cli.rs` | The same changes from the command line, for scripts |
| `src/components/Wallpapers.tsx` | First page: the list and the form for a new wallpaper |
| `src/components/Download.tsx` | A download with its button and explanation |
| `src/components/Enlarger.tsx`, `Finder.tsx` | The two downloads: Real-ESRGAN, and what finds the motion |
| `src/components/AddPicture.tsx`, `Characters.tsx`, `Motion.tsx`, `Display.tsx`, `Photo.tsx` | The pages of a wallpaper |
| `src/components/SavedPhotos.tsx` | The list of saved photos |
| `src/components/BringBack.tsx` | The list of what can be brought back |
| `src/components/PictureTools.tsx` | Brush, zoom and background controls, shared by both pages |
| `src/components/CigaretteCard.tsx`, `src/lib/items.ts` | Adding a cigarette, and moving it with the mouse |
| `src/components/PictureView.tsx`, `ScreenPreview.tsx` | Picture with zoom and brush, small copy of the screen |
| `src/components/DisplayPreview.tsx`, `src/lib/display.ts` | The whole screen with the clock and so on, drawn like the scripts and shaders of the wallpaper do |
| `src/lib/motion.ts` | First guess for the points, painted hair and the moving preview |
| `src/lib/history.ts` | Undo, the same on every page |
| `src/lib/backend.ts` | Types and calls of the backend |
| `src/lib/browser.ts` | Turns off what the window can do only because it is a browser page, such as reloading |
| `src/i18n/locales/` | Texts in English and Turkish, keep the keys identical |
| `src/shadcn/` | Made by the shadcn CLI |

- If the program is somewhere inside a wallpaper's folder, it opens that one at once.
- `WALLPAPER_ENGINE` selects another folder of Wallpaper Engine, so tests do not touch the real one. `REAL_ESRGAN` selects another folder with Real-ESRGAN, which `examples/cli.rs` needs.
- Real-ESRGAN is downloaded in one fixed version, checked with SHA-256. Its last Windows build is from April 2022. For a newer one change `URL`, `SIZE` and `SHA256` in `enlarger.rs`; the program then offers the download again.
- Brush lines are drawn twice: at once in the window (`retouch.ts`), and in the real picture when it is saved (`retouch` in `cutout.rs`). Keep both alike.
- Items are drawn twice as well: in the window (`drawItems` in `items.ts`) and in photos and small pictures (`draw` in `items.rs`). In the wallpaper they are layers of their own. For another item, add its picture to `items/`, to `sprite` in `items.rs` and to `SPRITES` in `items.ts`, and its texts.
- Every photo carries its character, place and color as JSON in a text of the PNG file (`Shot` in `photos.rs`). Photos from before 1.7.0 have only their file name, which is read instead and is rounded to a pixel.
- `templates/character-stage` is a Scene project without characters, preview and Workshop data. A new file in it also has to be added to `FILES` in `templates.rs`, a test checks that.
- All character layers are below one layer called `Characters`. Its scripts apply the position and size chosen in Wallpaper Engine.
- Cigarettes that are layers have their own switch `cigaretteshow<number>`. Its value in `project.json` is what is shown at first; `on` of the item in `info.json` follows it for photos and small pictures. Older versions of the program gave every version without a cigarette a layer for one, switched off. Those stay (`spare` in `project.rs`) until `no_cigarette` in `info.json` says that there is none. Pictures that were drawn with one share the switch `cigarette`. Wallpaper Engine shows only the one that fits, and `cigarettesmoke` only while it is on.
- Wallpaper Engine has no categories inside of categories: one reaches to the next property of the type `group`. So the accessories and the cigarette follow the settings of the character in the category **Character**, below a property of the type `text`. `gather` in `accessories/effect.rs` puts them there once, also those of older versions that had categories of their own; what is moved in the editor afterwards stays.
- The lists are made by `choose.rs`: `charactername`, one `version_<character>` for each character and one `pose_<character>__<version>` for each version. The value of the last one is the number of the picture, which all other settings end with. `when` gives the condition for the settings of one picture. Two lists cannot limit each other: Wallpaper Engine only shows or hides whole lists, and scripts cannot change a setting. Up to version 2.2.0 the pose came before the version; those wallpapers are converted with the next change that is saved, with the same defaults.
- Only the shown character is loaded. Wallpaper Engine loads all layers of `scene.json` at the start, also hidden ones, and keeps them: 17 pictures needed about 490 MB of video memory instead of 110. So the layers of the characters are in `characters_change.js`, which creates and destroys them. `loading.rs` puts them among the other layers when `scene.json` is read and back into the script when it is written, so the rest of the program does not notice. Wallpaper Engine only publishes files it finds by name, so the script also has a line `engine.registerAsset('...')` for each model. The textures of the effects are named in `materials/character_textures.json`, and the effects themselves are on the layer `Character Effects`, which is never shown: Wallpaper Engine does not find either of them from a script. **Export .mpkg** in its window (right click, **Send to Mobile Device**) packs a wallpaper without publishing it, so what gets into it can be checked. A picture that was shown once stays in memory until the wallpaper is closed, a script cannot change that. In the editor of Wallpaper Engine the characters are not in the list of layers.
- `characters_change.js` puts the lists together, loads the layers and writes the number of the shown version to `shared.character`, or `none`. Every script that needs it reads it from there: the character may also have changed by itself, and scripts cannot change a setting.
- What differs between two pictures is often one large part, because clothes touch each other. `things.rs` splits it by color; a line around something belongs to the thing that is reached with fewer changes of the color. Each thing includes its edge (`with_rims`), because exactly what was chosen is cut out: nothing may be added that was not green before. Up to version 2.2.0 it was cut out a few pixels larger; `exact` in `made` is missing for those, and `Compared::widened` does it for them, so they stay as they are. The window makes no result of its own while something is painted: it asks for the real one again and again, so `Compared::cut` only looks at what is around the chosen part.
- `accessories/<n>_chosen.png` is what was painted for an accessory, `<n>_second.png` its second picture if that was a file; `made` in `info.json` has the rest. For accessories without them, `redo.rs` reads what was painted from the finished patch and takes the version of the pose that gives the same patch again. If there is none, it makes a second picture from the finished patch.
- Every page that keeps changes until they are saved has one history for all of them (`useHistory` in `history.ts`). What happens while a mouse button is held down is one step, and so are quick turns of the wheel.
- Accessories with another color keep their shades: `recolor` in `accessory.frag` and `Paint::over` in `accessories.rs` do the same and have to stay alike. Only versions 1.15 and 1.16 of the program could add those; they keep working, but cannot be painted again.
- Motion is one effect for all characters, `motion/character_motion.frag`. Where the body, the eyes and the hair are comes from `motion.json` and `motion-hair.png` in the folder of the version. The preview runs the same shader and the same `motion_state.js` as the wallpaper, so it cannot look different; the few things around them exist twice and have to stay alike: `constants` and `mask` in `motion.rs`, `setUp`, `mask` and `outline` in `motion.ts`. The face behind closed eyes is only made in `lids.rs`; the preview gets it from there. All numbers of the movement itself are in the shader and in `motion_state.js`.
- The effect bends the picture, there are no separate parts. In the wallpaper a moving picture gets an empty edge, so that an elbow or the hair can move out of it. Where the picture cuts through the character, it stands still.
- `align.rs` finds the parts of a pose on a picture that was drawn again. It compares shades of gray, from coarse to fine, first the head, then each eye and the points of the body around it.
- `find.rs` runs three networks with [rten](https://github.com/robertknight/rten), without a graphics card: the face ([anime_face_detection](https://huggingface.co/deepghs/anime_face_detection), MIT), 28 points of the face ([anime-face-detector](https://github.com/hysts/anime-face-detector), MIT) and 26 of the body ([RTMPose](https://github.com/open-mmlab/mmpose/tree/main/projects/rtmpose), Apache 2.0). They only say about where things are. From there it follows the dark line of the lashes, and learns the color of the hair from the strands above the brows. The numbers in it were measured on 11 pictures that were set up by hand, and tried on 9 other poses, mirrored pictures and six other hair colors.
- The networks are downloaded in fixed versions, checked with SHA-256. `SOURCES` in `models.rs` has their addresses, `MOTION_MODELS` selects another folder with them. `cli.rs find <folder>` writes what would be found without changing the wallpaper.
- Editing an existing character keeps its crop and size, so its place, smoke and cigarette layer still fit. `follow` in `cutout.rs` carries the change over to a separate cigarette layer.

### Updates
The app reads `latest.json` of the newest published release. Update files are signed: the public key is in `src-tauri/tauri.conf.json`, the private one is the repository secret `TAURI_SIGNING_PRIVATE_KEY` and never in the repository. It must not be replaced, installed copies reject updates signed with another key.

The updater would run the setup, so the portable program replaces its exe itself (`src-tauri/src/portable_update.rs`). The release workflow signs the portable zip and adds it to `latest.json` as `windows-x86_64-portable`. The new exe is written only after the signature was checked, the old one is renamed to `wallpaper-scene-editor-update.old` and deleted at the next start, or put back if something fails. `data`, `Real-ESRGAN` and all other files stay as they are.

### Releasing
1. Set the same version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, and build once so the lock files follow.
2. Commit, then push a tag such as `v1.0.0`. `.github/workflows/release.yml` builds the installer and the portable zip into a draft release.
3. When every job is done, check the draft on GitHub and publish it. If a job fails, use "Re-run failed jobs".

## License
[MIT](LICENSE). Real-ESRGAN and the networks that find the body, the eyes and the hair are not part of this repository: the program downloads them, and they have the licenses of their authors.
