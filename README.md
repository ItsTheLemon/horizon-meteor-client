<img src="icon.png" width="96" align="right" alt="">

# Meteor Client for Horizon

**A utility mod with a module menu, HUD editor, ESP, Xray, chat tools and many more modules.**

A port of the Fabric mod [Meteor Client](https://github.com/MeteorDevelopment/meteor-client) by **MeteorDevelopment** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![ESP and tracers, Fullbright and Xray](screenshots/modules.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [26.3.55-horizon.4](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-horizon.4) | [meteor_client-26.3.55-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-meteor-client/releases/download/v26.3.55-horizon.4/meteor_client-26.3.55-horizon.4.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [26.3.55-horizon.3](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-horizon.3) | [meteor_client-26.3.55-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-meteor-client/releases/download/v26.3.55-horizon.3/meteor_client-26.3.55-horizon.3.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [26.3.55-26.3-horizon.3](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-26.3-horizon.3) | [meteor_client-26.3.55-26.3-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-meteor-client/releases/download/v26.3.55-26.3-horizon.3/meteor_client-26.3.55-26.3-horizon.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

**New: addons.** From version horizon.3 on, other mods can add modules to this client. The first one is [Meteor Addons for Horizon](https://github.com/ItsTheLemon/horizon-meteor-addons): 35 modules for mace fighting, crystal PvP and everyday tools, from eight well-known Meteor addons. Older versions can't load it.

## About

Meteor Client is a utility client for Minecraft. It bundles more than 160 modules, which are small features you switch on one at a time: seeing mobs through walls, lighting up caves, showing your coordinates on screen, flying, or refilling your hotbar. It is best known on anarchy servers, where such tools are allowed, and it is just as useful in your own worlds.

You press one key and get a window with every module, sorted into six columns. Left click switches a module on, right click opens its settings, and each module can get its own key. Nothing is on when you start, so you choose what the client does. Many servers forbid this kind of client and ban for it, so read the rules of a server first.

## Features

- **Module menu.** Every module in six columns, with a search box that also finds single settings. Left click switches a module on or off, right click opens its settings. You can mark favorites, copy a module's settings and give it a key.
- **Render modules.** See more of the world. *Esp*, *Tracers* and *Nametags* point out players, mobs and items. *Storage Esp* and *Block Esp* show chests and chosen blocks through walls. *Xray* leaves only the blocks you list, *Fullbright* removes the dark, and *Freecam*, *Zoom*, *Light Overlay*, *Trajectories*, *Waypoints* and *No Render* do what their names say.
- **Player modules.** Small chores done for you. *Auto Tool* takes the right tool, *Auto Eat* eats, *Auto Replenish* refills your hotbar, *Auto Fish* fishes and *Chest Swap* trades chestplate for elytra. *Reach*, *Speed Mine* and *Fast Use* change how far and how fast you act, and *Name Protect* hides your name on your own screen.
- **Movement modules.** *Flight*, *Speed*, *Step*, *Jesus*, *Spider* and *High Jump* change how you move. *No Fall* tries to prevent fall damage, *Velocity* stops hits and blasts from pushing you, *Safe Walk* keeps you on the edge, *Scaffold* places blocks under you, and *Elytra Fly* gives you more control in the air.
- **Combat modules.** Made for servers with open player fighting. *Kill Aura* attacks for you, *Crystal Aura*, *Anchor Aura* and *Bed Aura* handle explosives, *Auto Totem* keeps a totem in your off hand, *Auto Armor* equips armor, and *Surround* and *Hole Filler* place blocks around a fight.
- **World modules.** Bigger jobs in the world. *Nuker* and *Vein Miner* break blocks, *Highway Builder* builds highways, *Spawn Proofer* covers dark spots, *Auto Breed*, *Auto Shearer* and *Auto Smelter* do farm work, *Stash Finder* notes chunks with many chests, and *Timer* changes the game speed on your side.
- **Misc modules.** *Better Chat* adds timestamps, player heads and a longer history. *Auto Reconnect* joins again after a disconnect, *Notifier* tells you about events, *Inventory Tweaks* helps with sorting, *Notebot* plays songs on note blocks, and *Discord Presence* shows what you play.
- **HUD you can arrange.** Text, armor, inventory, map, compass, potion timers, player radar and more, 15 kinds of element in all. You drag them around in an editor. Text elements can show live values such as position, speed, ping or FPS.
- **Addons.** Another Horizon mod can add its own modules, menu tabs and HUD elements. [Meteor Addons for Horizon](https://github.com/ItsTheLemon/horizon-meteor-addons) does that.
- **Commands.** Type a command in chat with `.` in front of it. You can switch modules, change settings, set waypoints, look into another player's armor and more. `.commands` lists them all.
- **Profiles, macros and friends.** Save sets of modules, HUD and waypoints as profiles, and load one when you join a certain server. Macros send chat lines or commands with one key. Friends get their own color, and combat modules can leave them alone.
- **Proxies.** Add a SOCKS proxy and switch it on in the multiplayer screen. All server connections and server list pings then go through it. If the proxy fails, the connection fails too. It never falls back to a direct one.

## Getting started

1. Load a world.
2. Press **Right Shift**. You can also open the menu from Options > Mods > Meteor Client > Config.
3. Find *Fullbright* in the Render column and left click it. The world lights up.
4. Right click a module to see its settings. *Esp* and *Tracers* only show players at first. Add mobs in their *Entities* setting.
5. Open the *HUD* tab at the top and switch the HUD on there, or type `.toggle hud` in chat.
6. Set a key for a module you use often, under *Bind* in its settings.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The module menu](screenshots/gui.jpg)
*The module menu*

![ESP on mobs](screenshots/esp.jpg)
*ESP on mobs*

![Fullbright at night](screenshots/fullbright.jpg)
*Fullbright at night*

![Xray shows only ores](screenshots/xray.jpg)
*Xray shows only ores*

![Chests seen through stone](screenshots/storage.jpg)
*Chests seen through stone*

![Name tags with health](screenshots/names.jpg)
*Name tags with health*

![The settings of a module](screenshots/module.jpg)
*The settings of a module*

![The Config tab](screenshots/config.jpg)
*The Config tab*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open GUI | `Right Shift` | Opens the module menu |
| Open Commands | `.` | Opens chat with the command prefix |
| Bind (in each module's settings) | `not set` | Switches that module on or off |
| Bind (in the HUD tab) | `not set` | Shows or hides the HUD |

## Commands

| Command | What it does |
| --- | --- |
| `.commands` | Lists all commands |
| `.help <command>` | Shows what a command does |
| `.toggle <module>` | Switches a module. `.toggle hud` switches the HUD |
| `.modules` | Lists all modules |
| `.settings` | Shows or changes a module's settings |
| `.bind <module>` | Binds a module to the next key you press |
| `.binds` | Lists bound modules |
| `.reset` | Resets settings |
| `.profiles` | Loads and saves profiles |
| `.friends` | Manages friends |
| `.macro` | Runs a macro |
| `.waypoint` | Manages waypoints |
| `.peek` | Shows what is inside a held storage item |
| `.inventory <player>` | Shows parts of another player's inventory |
| `.ender-chest` | Shows your ender chest as you last saw it |
| `.server` | Shows information about the server |
| `.vclip`, `.hclip` | Moves you through blocks, up or down, or sideways |
| `.rotation` | Changes where you look |
| `.drop` | Drops chosen items |
| `.give`, `.enchant` | Gives or enchants items. Needs creative mode |
| `.gamemode` | Changes your game mode on your side only |
| `.disconnect` | Leaves the server |

## Settings

<details>
<summary><b>Config tab: Visual</b> (12)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Custom Font | on | Uses the client's own font instead of the game's |
| Font | Comfortaa | Which font to use. JetBrains Mono and the fonts on your computer are there too |
| Rainbow Speed | 0.5 | How fast rainbow colors change |
| Title Screen Credits | on | Shows Meteor's credits on the title screen |
| Title Screen Splashes | on | Uses Meteor's splash texts on the title screen |
| Custom Window Title | off | Shows your own text in the window title |
| Friend Color | cyan green (0, 255, 180) | The color for friends |
| Sync List Setting Widths | off | Stops list screens from moving while you add or remove entries |
| Accounts Button | TopRight | Where the Accounts button sits in the multiplayer screen, or Hidden |
| Account Status | on | Shows the current account in the multiplayer screen |
| Proxies Button | TopRight | Where the Proxies button sits in the multiplayer screen, or Hidden |
| Proxy Status | on | Shows the current proxy in the multiplayer screen |

</details>

<details>
<summary><b>Config tab: Modules</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Hidden Modules | none | Modules to leave out of the menu |
| Module Search Count | 8 | How many results the search box shows |
| Search Module Aliases | on | Also searches other names of modules |

</details>

<details>
<summary><b>Config tab: Chat and Misc</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Prefix | `.` | What a command starts with |
| Chat Feedback | on | Writes a chat line when something is switched |
| Delete Chat Feedback | on | Replaces the last such line instead of adding another |
| Rotation Hold | 4 | How many ticks a turn that only the server sees is held |
| Use Team Color | on | Esp and Tracers use a player's team color |

</details>

<details>
<summary><b>GUI tab</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Theme | Meteor | Meteor or Meteor Rounded |
| Scale | 1.0 | Size of the menu |
| Module Alignment | Center | Alignment of module names |
| Category Icons | off | Adds an item icon to each column |
| Modules Help Text | on | Shows the click help at the bottom left |
| Hide HUD | off | Hides the HUD while the menu is open |
| Accent Color | purple | Main color of the menu |

</details>

<details>
<summary><b>HUD tab</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Custom Font | on | HUD text uses the client's font |
| Hide In Menus | off | Hides the HUD in inventories and game menus |
| Text Scale | 1.0 | Size of HUD text |
| Text Colors | white, gray, green, red | Colors that text elements use |
| Border | 4 | Space to the edge of the screen |
| Snapping Range | 10 | How close an element must be to snap in the editor |
| Bind | not set | Key that shows or hides the HUD |

</details>

<details>
<summary><b>Every module has its own settings as well. Right click it in the menu. All of them have these</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Bind | not set | Key for the module |
| Toggle on bind release | off | Switches the module again when you let go of the key |
| Chat Feedback | on | Writes a chat line when this module is switched |

</details>

## Differences from the Fabric mod

- *Xray* and *Wall Hack* cannot make blocks see-through. An opacity below 255 hides the blocks.
- *Ambience* has no custom lava color.
- *No Render* has no switches for obfuscated text and texture rotations, and its *Pillar* choice for banners still shows the whole banner.
- *Anti Packet Kick* cannot lift the packet size limits. Horizon always drops broken packets by itself.
- *Packet Canceller* and *Packet Logger* do not see keep-alive, cookie and configuration packets.
- *Server Spoof*: the server sees the brand `vanilla` while you join, and your custom brand right after.
- *Name Protect* changes your name in chat, the player list and your own name tag, but not in scoreboards or titles.
- *Better Tooltips* does not show which variant an axolotl bucket or salmon bucket holds.
- *Auto Reconnect*: its two buttons sit below the game's own buttons, which do not move up to make room.
- The Accounts screen is there, but you cannot sign in to another account with it. Use the Horizon launcher for that.
- Baritone is not included. *Excavator* and *Infinity Miner* are missing without it, and so is the smart mode of *Auto Walk*.
- The Tw Cen MT and Pixelation fonts are not included, because their licences do not allow it. You can still pick them if they are installed on your computer.
- Meteor addons for Fabric do not work. An addon has to be written for Horizon, like [Meteor Addons for Horizon](https://github.com/ItsTheLemon/horizon-meteor-addons).

## Multiplayer

This is a utility client. Most servers forbid it and can ban you for it. Use it in singleplayer, on your own server, or where the server allows it. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**What has been tried in game?**  
The menu and a module's settings, *Esp*, *Tracers*, *Nametags*, *Storage Esp*, *Xray*, *Fullbright*, *Better Chat* and *Name Protect* in chat, the HUD, key binds, a few commands, and that settings are saved, all in singleplayer. On a local server: joining, commands, *Esp* and *Packet Logger*'s settings window.

**What has not been tried yet?**  
Most other modules on this Horizon version, among them nearly all of Combat, Movement, Player and World. Nothing was tried on a public server. Proxies, *Auto Reconnect* and *Server Spoof* were not tried at all. The player list changes of *Better Tab* were not seen either. Please open an issue if something does not work.

**Can I use Meteor addons?**  
Not the ones for Fabric. Addons written for Horizon work from version horizon.3 on. Get the ones that exist [here](https://github.com/ItsTheLemon/horizon-meteor-addons).

**Can I get banned for using this?**  
Yes. Many servers do not allow clients like this one, and some modules are easy for them to detect. Use it in your own worlds and on servers that allow it.

**Why does Esp not show mobs?**  
It only shows players at first. Right click *Esp* and add the mobs you want in *Entities*. *Tracers* works the same way.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-meteor-client`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-meteor-client/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Meteor Client belong to **MeteorDevelopment**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-meteor-client/issues) and not to them.

- Original mod: [source code](https://github.com/MeteorDevelopment/meteor-client), GPL-3.0
- Meteor Rejects: by AntiCope, [GPL-3.0](https://github.com/AntiCope/meteor-rejects), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

Website of the original: <https://meteorclient.com>. The *Meteor Rounded* theme comes from Meteor Rejects. Fonts: Comfortaa (OFL 1.1) and JetBrains Mono (Apache 2.0). A few files adapt code from Horizon (LGPL-3.0).

## Licence

GPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-comfortaa](LICENSE-comfortaa), [LICENSE-jetbrains-mono](LICENSE-jetbrains-mono). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
