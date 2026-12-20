# Changelog

All notable changes to SlotPilot are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
It is generated from the commit messages with [git-cliff](https://git-cliff.org) (`git-cliff -o CHANGELOG.md`).

## [0.2.0] - 2026-12-20

Themes, race views of your own and plugins, in extension packages; start modes with reaction times, pursuit starts and start buttons; and a first connector for the Carrera Digital Control Unit. A summary by area, then every change since 0.1.0.

### Racing

- Start modes for each occasion: five-light start, traffic light, drag tree Sportsman and Pro, start by race control and Le Mans start, on the screens and on lamps at the track.
- Every driver's reaction time at the start, in the race views, the result and the statistics.
- Pursuit and handicap starts from the best laps of the qualifying.
- Start buttons at the track, and lanes that share a track power relay.
- A name for each run, given before the start or later on its result.

### Themes, race views of your own and plugins

- Extension packages hold themes, layouts, certificate designs and plugins; the new Extensions page installs, makes, exports and deletes them, and backups keep them.
- Themes (Neon, Scanner, Masters of the Circuit, or your own with the club's colours, fonts and logo): one for the race views and one for the other pages.
- Race views of your own, made of blocks in an editor with the live race view as its preview; the designs that come with SlotPilot are made of blocks too.
- Certificate designs of your own, laid out in an editor.
- Plugins: race views and blocks written in JavaScript, run only once an administrator approves their package.

### Results and printouts

- Printouts always print light, with a logo for printouts at the top; the race views show one logo.
- A result links to the race evening that counts it; the statistics name the run of a best lap.

### Hardware

- The Carrera Digital Control Unit of a 124 or 132 track, by cable or Bluetooth LE: races follow its start lights, start key, fuel and pit lane. It is built against the published protocol and a simulated Control Unit and **not yet tried on a real Control Unit**.

### Operations

- A backup of everything before a new version changes the database.
- A side menu grouped by task, presets shown in the menu if marked so, and the start page and any presets opened in a browser after the service starts.
- The pages load scripts and connections only from SlotPilot itself; the service checks the login before it reads an upload and limits guest sign-ups and WebSocket messages; over 90 fixes.

### Upgrading from 0.1.0

Install 0.2.0 as you installed 0.1.0; the database, profiles and settings carry over. The [updates page](https://element54.github.io/slotpilot/latest/operations/updates.html) of the handbook has the details and the way back. What breaks:

- Track profiles list every button in one list, `buttons`, when 0.2.0 saves, exports or serves them over the API; 0.1.0 cannot read such a profile. 0.2.0 reads the profiles of 0.1.0 and writes the new form when they are saved.
- The HTTP API answers errors as problem details (`application/problem+json`, the code at the end of `type`) instead of `{"error": code}`. Programs that read `error` need updating.
- Extension packages in the manifest format of the development builds before this release (one kind, one part) are refused; a package now lists its parts by kind.
- Links and QR codes made by 0.1.0 with `theme=light` or `theme=dark` lose their colour scheme; make them again on Set up a display.

### All changes

#### Added

- **core:** Start modes and their sequences ([8f10d82](https://github.com/element54/slotpilot/commit/8f10d82a9171be07602de6c485a6af37c7212961))
- **core:** Pursuit gaps and a staggered start ([aaf1cbd](https://github.com/element54/slotpilot/commit/aaf1cbde06803298f47467ed1682637f4b71eb3a))
- **core:** Reaction times ([18dd068](https://github.com/element54/slotpilot/commit/18dd068f86444502f8085404f7e42619ebec1e14))
- **store:** Start light types in track profiles ([bb0d848](https://github.com/element54/slotpilot/commit/bb0d848dc8891a1c06d7613a9613976e8751bca7))
- **cc:** Start lights show the lamps of their type ([087b034](https://github.com/element54/slotpilot/commit/087b03477878be6ced12878ed2a4e20cc5ba4cda))
- Start mode per occasion in race profiles ([2fbc1f2](https://github.com/element54/slotpilot/commit/2fbc1f2cbf25608499ca1269cdf6b3d67cc0f5d3))
- **ui:** Start light types in the track profile editor ([0d8469b](https://github.com/element54/slotpilot/commit/0d8469bc0a7fbbabca1957b22dfbd7476348d7b4))
- **server:** Every start mode in the countdown ([36f3169](https://github.com/element54/slotpilot/commit/36f3169f56a127bd5dd66e1861b9427e184a753d))
- Pursuit start in race profiles ([d4a1e86](https://github.com/element54/slotpilot/commit/d4a1e8614cd89308688305f733de24be910e7cb6))
- **ui:** The start lights of every start mode on the screens ([2ac48bf](https://github.com/element54/slotpilot/commit/2ac48bfcca55f423955e1db53b8621937dc4418e))
- **server:** Each start light at the track shows its own type ([268b207](https://github.com/element54/slotpilot/commit/268b207a39c1c339b7e53427abb5a4f37e2585ba))
- **ui:** Hints about which start lights show a start mode ([7925259](https://github.com/element54/slotpilot/commit/79252599029f3de96c98a6472e5645d632cbe4c8))
- **server:** Reaction times after every start through a start mode ([fa94fb4](https://github.com/element54/slotpilot/commit/fa94fb4df4fdc521a98c8d6a20fa01f68827eb1d))
- **ui:** Reaction times in the race views and the result ([701a185](https://github.com/element54/slotpilot/commit/701a1856c7e7ee573aa55440e110dcfbdc7fd6b0))
- Reaction times in the statistics ([9b33cf9](https://github.com/element54/slotpilot/commit/9b33cf98b7d8e09f400b59bbe52fb529d365a464))
- **server:** Pursuit start with a green of its own per lane ([a1263ca](https://github.com/element54/slotpilot/commit/a1263cae9ec1e98358f3a9e0eb0b526001b4c46d))
- **ui:** Pursuit start in the race views and the result ([5c3a6ed](https://github.com/element54/slotpilot/commit/5c3a6edcfbfc502762332d4774e270aa25ff5a4c))
- Start-light hints know which lamps each light has wired ([2a55dff](https://github.com/element54/slotpilot/commit/2a55dff3d9304913880105b311b6202711cb4566))
- Show the start gaps to race control before a pursuit race ([92dee72](https://github.com/element54/slotpilot/commit/92dee72ab24e55dfa27124585f1ba54ae327fa9a))
- **ui:** Count down each lane's start on the race page ([9f3eaf5](https://github.com/element54/slotpilot/commit/9f3eaf57ab7c183deebdaeb82c81bffd50462a31))
- **server:** **BREAKING:** Answer API errors as problem details ([6a02138](https://github.com/element54/slotpilot/commit/6a021381dfa7adfd82025dae07461fa7bcafe3ec))
  - Error answers of the HTTP API no longer carry `{"error": code}`. They are problems (application/problem+json) whose `type` ends in `#<code>`.
- **ui:** The area of each page in the document ([e7320f1](https://github.com/element54/slotpilot/commit/e7320f131bddb75eae968aa74fa9339098f53ce3))
- **ui:** Forms from a description ([d3dd09c](https://github.com/element54/slotpilot/commit/d3dd09c77d8593e8609fa80759a07e5f67034f60))
- **store:** Extension packages in the data folder ([2a315cc](https://github.com/element54/slotpilot/commit/2a315ccae9d8817bff61271175a45f0423407d90))
- **store:** Extensions in backups ([7d936e7](https://github.com/element54/slotpilot/commit/7d936e782f755699462caa21bad5833ba5ce86fb))
- **store:** Built-in themes besides the standard ([d836fb5](https://github.com/element54/slotpilot/commit/d836fb5413a219c4adb3251a433c62242f34426e))
- **store:** The theme chosen per area as a setting ([f5297a4](https://github.com/element54/slotpilot/commit/f5297a41f617bec4e6cc63be42a23369fc8ccc5b))
- **server:** A sample race to preview views with ([700002f](https://github.com/element54/slotpilot/commit/700002fbaa756a1c51a976453d04d4ee9b35044f))
- **server:** Upload, list, export and delete extensions, and serve their files ([97bde68](https://github.com/element54/slotpilot/commit/97bde68b22ff3fdff56859a4c0a059c087de6b5e))
- **server:** Read themes and choose one per area ([167c461](https://github.com/element54/slotpilot/commit/167c461c000575b70a35d1edda9dabafdbf38032))
- **ui:** Apply the chosen themes ([58dbf94](https://github.com/element54/slotpilot/commit/58dbf94bdd8ee8fbedcebed6b6c655d22c96020d))
- **server:** Create and edit themes ([7a3499f](https://github.com/element54/slotpilot/commit/7a3499f3cc277ab4df4d8018d932eecb6c256b63))
- **ui:** A display theme per preset and link ([858afdc](https://github.com/element54/slotpilot/commit/858afdc44bd38dcbd0d53859fb19b632d47622e3))
- **ui:** Text links in a design value themes can set ([476fcd5](https://github.com/element54/slotpilot/commit/476fcd5cee62daad8b3692ed87b2a6e1a701622b))
- **ui:** The extensions page with its themes tab ([1813f6e](https://github.com/element54/slotpilot/commit/1813f6ee0230ac3b871535d3f3cacf93b696d08d))
- **ui:** A shared preview with sample data or live ([425cbe2](https://github.com/element54/slotpilot/commit/425cbe2f74a67201444f6c3a3552ac634eab8904))
- **ui:** Theme editor ([50fc524](https://github.com/element54/slotpilot/commit/50fc5247ecb22903a69d36171bf3fa3170631fcf))
- **ui:** Printouts always light and without a theme ([a6fb22a](https://github.com/element54/slotpilot/commit/a6fb22a5a87435ff828117abafc6d876e7a0e95e))
- **server:** A logo for printouts ([ff75e17](https://github.com/element54/slotpilot/commit/ff75e17a72ef5bc297ffa9bd392e9c3dc7ec6372))
- **store:** The certificate design format ([a5b21aa](https://github.com/element54/slotpilot/commit/a5b21aa48ca2428caaae53dab579c328dfc5b226))
- **ui:** A logo at the top of every printout ([2abdc29](https://github.com/element54/slotpilot/commit/2abdc29cdf731d82b28a9deb7db41540e09ec04d))
- **ui:** The logo for printouts in the result settings ([ac8350d](https://github.com/element54/slotpilot/commit/ac8350db68f69e1e84ec62b6d25ea9bf8491c435))
- **store:** Load certificate design packages ([6b1f9b6](https://github.com/element54/slotpilot/commit/6b1f9b680ade38edcd5302ffa601fda22c90004c))
- **store:** The certificate design setting names designs of one's own ([0ba05d1](https://github.com/element54/slotpilot/commit/0ba05d165e8ab7505bb1db4ac3ec3214367d4eb3))
- **store:** Make and change certificate designs ([6ea4dc6](https://github.com/element54/slotpilot/commit/6ea4dc6c2868fa790762edcc24c48a982f6abb4e))
- **ui:** Certificates show the logo for printouts ([b5fefd8](https://github.com/element54/slotpilot/commit/b5fefd84d9fa13dc529e8f4bc0bccf7d3bd1d40f))
- **server:** Read certificate designs and choose one of one's own ([8bfc36e](https://github.com/element54/slotpilot/commit/8bfc36e5c998aa275ade88356cc3128dc0cd89c1))
- **server:** Make and change certificate designs over the API ([e313626](https://github.com/element54/slotpilot/commit/e31362656d7f63882b89a0ecc3a0e81d1cc30db1))
- **ui:** Draw certificate designs of one's own ([436ca6c](https://github.com/element54/slotpilot/commit/436ca6c53e8d55ccca721b35c56554ed6205415e))
- **ui:** The model of the certificate design editor ([ba11418](https://github.com/element54/slotpilot/commit/ba114183016d32f118d45c7a4d3d6fab7be1d7d2))
- **ui:** Print certificate designs of one's own ([1aa4fff](https://github.com/element54/slotpilot/commit/1aa4fff69ed84736f9b583d64ca79882aa88804a))
- **ui:** Drag and resize fields on the certificate page ([61aa45a](https://github.com/element54/slotpilot/commit/61aa45a50699c09835f3ca3b705260408205a594))
- **ui:** The certificates tab of the extensions page ([dc26060](https://github.com/element54/slotpilot/commit/dc260609e3ce3ba75f5816b79a46f20bc546b06e))
- **ui:** Certificate design editor ([d16addd](https://github.com/element54/slotpilot/commit/d16addd29ad9c43a2595f111a412658be35dda22))
- **server:** Display names up to 128 characters ([121dbde](https://github.com/element54/slotpilot/commit/121dbde813067a1e138b81cb0aba6640d5851eb6))
- **ui:** Race views named slotpilot-…, their old names still understood ([03973a9](https://github.com/element54/slotpilot/commit/03973a9c36ef2842db59b73878e509ac90068e83))
- **store:** Layout packages ([d3e52ac](https://github.com/element54/slotpilot/commit/d3e52ac44246c00517b0eb4f26c363b222ef6552))
- **ui:** The layout format in the browser ([76874c8](https://github.com/element54/slotpilot/commit/76874c840594e907bb7e924a8022f2a39b76e3e5))
- **store:** Making layouts, and packages on and off ([4f5e0e7](https://github.com/element54/slotpilot/commit/4f5e0e77029b17edae149e323483078fb3f8f38b))
- **ui:** Drawing a layout ([4e3937b](https://github.com/element54/slotpilot/commit/4e3937b46dfbe6ba841f7122b364a986961c2565))
- **server:** The layout API and what displays need ([13f4140](https://github.com/element54/slotpilot/commit/13f41402fa74f77e54d2f4fcbd01aa18ae5f97c9))
- **ui:** The logic of the layout editor ([d079af4](https://github.com/element54/slotpilot/commit/d079af48295ca2ef58c06af1b1464af039455ec2))
- **ui:** Blocks of the race ([10e248e](https://github.com/element54/slotpilot/commit/10e248e715bb8d3a2d55eed4253a696f4cd26574))
- **ui:** Layouts in the directory of views ([ca8565b](https://github.com/element54/slotpilot/commit/ca8565b3cb6e18cf64b6ec1d7e264ca8254085fb))
- **ui:** Layouts in the chooser and the menu, and in the picture comparison ([bf85e24](https://github.com/element54/slotpilot/commit/bf85e24fb9c289aa679b31cc82d9e768e23866b2))
- **ui:** Blocks of times and of the kinds of race ([aa309e2](https://github.com/element54/slotpilot/commit/aa309e249b40519df1f2739a564b773c3b1d9aeb))
- **ui:** The layouts tab ([26dbe69](https://github.com/element54/slotpilot/commit/26dbe690bf497f19ee18f4f918e801b21cdf44dc))
- **ui:** Blocks of design ([2914780](https://github.com/element54/slotpilot/commit/2914780446ed39e4a8dc421f61a28e585e3eb2a8))
- **ui:** Blocks of commands and the phone ([5e25c3d](https://github.com/element54/slotpilot/commit/5e25c3d7fbaa9c9274a8dfdd788c088a60413aa6))
- **ui:** The layout editor with its live preview ([3ab9137](https://github.com/element54/slotpilot/commit/3ab9137b7f91028671adb6fc889b5b0460aa1cca))
- The sign-up key for the sign-up block ([999ab8e](https://github.com/element54/slotpilot/commit/999ab8e0c345c292746aeed57a855a5dcde39a09))
- **store:** Plugin packages ([4b5b470](https://github.com/element54/slotpilot/commit/4b5b4708922c03a4ab3db1cdaf2be889294b50f7))
- **server:** Managing plugins ([3677d69](https://github.com/element54/slotpilot/commit/3677d690b221796df9391ba9e98f1639ab82d811))
- **server:** A content security policy for the pages ([c288908](https://github.com/element54/slotpilot/commit/c2889083cdaca379e4d74aabce2017f7a52a7b21))
- **ui:** The plugins tab ([4f12ba5](https://github.com/element54/slotpilot/commit/4f12ba589399d7ac64ce4a3e7b5917c4164b04d6))
- **ui:** Views and blocks of plugins ([c5b1a5c](https://github.com/element54/slotpilot/commit/c5b1a5c002b5f5481576e81035ce272a82369647))
- **ui:** The type file and examples of views and blocks ([ed79602](https://github.com/element54/slotpilot/commit/ed79602dad6b8e6592d57f3fefe05fe5a589f280))
- Open several start targets in the browser ([9510fe8](https://github.com/element54/slotpilot/commit/9510fe80659894f5e3ac4d4603b10243aab96212))
- Back up before the database schema is upgraded ([8c03f6a](https://github.com/element54/slotpilot/commit/8c03f6a7be84d7282e123e52a878253e41f13003))
- Presets can show in the menu, displays menu built from them ([2d8396d](https://github.com/element54/slotpilot/commit/2d8396dde34f745c1c61d9565c3e84d872b01003))
- A click on a table row opens it ([5714512](https://github.com/element54/slotpilot/commit/57145123fcb8bead156ee5455446031790b1f2ab))
- A race can have a name ([4f6a466](https://github.com/element54/slotpilot/commit/4f6a46633e4b6adc9fac68f627dda06b0137cbe5))
- One logo in race views and printouts ([c9f1510](https://github.com/element54/slotpilot/commit/c9f1510b17db3206eb02b2e57436fe1651608785))
- Name a race when starting it or later ([b56b17f](https://github.com/element54/slotpilot/commit/b56b17f261062c2a16f367172cb64c759839e32d))
- No product lettering on certificates and the vintage board ([913ab83](https://github.com/element54/slotpilot/commit/913ab83d3b7b7a417920a1f0cac17fe890d20141))
- **BREAKING:** Extension packages hold several parts ([a15ff31](https://github.com/element54/slotpilot/commit/a15ff3183234e953e3e1cee4128df7bef5eb9cad))
  - The manifest format changed (no kind and single part); packages of the old format are refused, ids of parts are `<package>/<part>` in the API, links and settings.
- A tidier Themes tab with a preview beside the list ([5aac362](https://github.com/element54/slotpilot/commit/5aac362d5832968665c1c7315330295d05e9f9d8))
- An Installed tab lists and manages extension packages ([e92be8b](https://github.com/element54/slotpilot/commit/e92be8b65f40c30295ff1bfaffa8a459fb30d084))
- Copy the built-in certificate designs ([dcccc27](https://github.com/element54/slotpilot/commit/dcccc27a97f983656fca72f41e0e9a2622a9bad6))
- Placeholders in the text block of layouts ([2d11574](https://github.com/element54/slotpilot/commit/2d1157439c7c33a185467eb5259e613afc57f45b))
- Choose the package when making or copying a part, remove single parts ([0e53d73](https://github.com/element54/slotpilot/commit/0e53d7358ab5b68a141212a6a98de1a76ae7c4bc))
- A side menu grouped by task ([efc5be0](https://github.com/element54/slotpilot/commit/efc5be024bceaa2d507c81be861c0903d058f5c1))
- Ask again when a replaced package's plugins want more ([58f978a](https://github.com/element54/slotpilot/commit/58f978abba2774cd38da01a83b8f9132832f844a))
- Link a result to the race evening that counts it ([b8fef3e](https://github.com/element54/slotpilot/commit/b8fef3e4d6a6713512f32eb641842181db7d4a2a))
- Name the run of a best lap in the statistics ([284ea49](https://github.com/element54/slotpilot/commit/284ea499d03375dcfc9f656257f7e9d08ae105e7))
- Share the name of the next run as part of the setup ([3a1da52](https://github.com/element54/slotpilot/commit/3a1da5231ae16ea98f3ed263503d9b3b97eca4d5))
- Let lanes share a power relay ([4d519c7](https://github.com/element54/slotpilot/commit/4d519c7385c9cc445de7f1161c5d937e9d5a77ab))
- **store:** Start buttons and their hold time in track profiles ([91a2e8f](https://github.com/element54/slotpilot/commit/91a2e8fc3f7b9190026ff2be5f2a1a77482af67d))
- **cc-wiring:** Start buttons that fire once held ([0e5fb91](https://github.com/element54/slotpilot/commit/0e5fb91b57f4e28d3241d012841657399910eb9a))
- **server:** Start or resume by a start button at the track ([5552e0c](https://github.com/element54/slotpilot/commit/5552e0c337474df6dd5da78a992d73ab9507dfa4))
- **ui:** Start buttons in the track profile editor and the track test ([09a2fcd](https://github.com/element54/slotpilot/commit/09a2fcd00a850e112e0398b8b0dd5414535a79ca))
- **store:** **BREAKING:** One list of buttons in track profiles ([18237da](https://github.com/element54/slotpilot/commit/18237da46adb2ffe2e28547c603f1fc45978c1ca))
  - Track profiles are written, exported and served by the API with buttons instead of the lanes' chaos_button, chaos_buttons and start_buttons; versions before this one cannot read a profile saved by it, and programs reading those fields read buttons instead.
- **ui:** One list of buttons in the track profile editor ([88fcabd](https://github.com/element54/slotpilot/commit/88fcabd43feeeb4bdeaa251b77904352a5d5085f))
- **cc-carrera-cu:** Codec of the Control Unit's frames ([acfedb8](https://github.com/element54/slotpilot/commit/acfedb89f2cf2ba79e76e3ef9d1d8af786e4f47f))
- **cc:** Controller keys, fuel kept by the controller, false starts without a car ([f0d88c7](https://github.com/element54/slotpilot/commit/f0d88c7ba3525ff87cfd6d1faf80c7ab7c6d6e2e))
- **cc-carrera-cu:** Lock-step poll loop, clock and start lights ([cca64e5](https://github.com/element54/slotpilot/commit/cca64e5c8157d2762450e51addd4d00c9c430765))
- **cc-carrera-cu:** Fake Control Unit for tests ([0a75532](https://github.com/element54/slotpilot/commit/0a75532b71c3af0e8efe4158a0ba410633367f69))
- **cc-carrera-cu:** The Control Unit on its serial cable ([aa9b10d](https://github.com/element54/slotpilot/commit/aa9b10dd3d16e22137dd61ad30dc459508a47be5))
- **cc-carrera-cu:** The Control Unit over Bluetooth LE ([a57304c](https://github.com/element54/slotpilot/commit/a57304c3a80ba8ce87108d51023afbcf058cdf04))
- The Carrera Digital Control Unit as a kind of track device ([82f7f15](https://github.com/element54/slotpilot/commit/82f7f1521a5230a0a5320165a4b2faf1cbdadaea))
- Control Units in the track profile and its editor ([10e9bc4](https://github.com/element54/slotpilot/commit/10e9bc435a9959c5586497bc61130d0f1b41ca0a))
- Races follow a Control Unit's start lights and start key ([855d8ed](https://github.com/element54/slotpilot/commit/855d8ed2bbd4d631f0d738f947be644ec9489946))
- Fuel and pit stops follow a Control Unit's fuel switch ([87e2556](https://github.com/element54/slotpilot/commit/87e255678c8b94adfa3bf4ac134b7f4c3adf7077))
- **server:** Control Unit timer reset and masks of cars without a driver ([88c6fb7](https://github.com/element54/slotpilot/commit/88c6fb7ede03aa5e3214e4d5ae6c0ce0a78e3c5d))
- The connector test takes a Control Unit ([2405f9d](https://github.com/element54/slotpilot/commit/2405f9d80366fa945d133e59ffc8a60d37fc6da9))

#### Fixed

- **packaging:** Word development builds after a release as on the way to the next patch ([fd0cf74](https://github.com/element54/slotpilot/commit/fd0cf748a70fb8d8aff1b5d7ccf0e5a88fd530fe))
- **ui:** Show long names in the profile editors' tables whole on a phone ([e6e4ead](https://github.com/element54/slotpilot/commit/e6e4ead642ac7921c17d9934025653edeb17f7a4))
- **ui:** Show a device's connection below its kind in the device table ([773eec3](https://github.com/element54/slotpilot/commit/773eec3ced09cbe5a27ca9c81cc70b208f2afce1))
- **server:** Read the wall clock once per command ([e8222fa](https://github.com/element54/slotpilot/commit/e8222facb99b28b85e3df4aa31f9d2fc6adc71a0))
- **cc-legacy:** Take an answer that is there when the time is up ([d53d519](https://github.com/element54/slotpilot/commit/d53d519fdeda8dc1aae74a8cd999333efebd0794))
- **ui:** The winner's place in the lane colour on the winner screen ([e45e162](https://github.com/element54/slotpilot/commit/e45e162d36b8bc901a31b089d577a90654d69757))
- The warranty clause of the licence ([74a212b](https://github.com/element54/slotpilot/commit/74a212b8a19ce02e00e7f88df1e3a2500a5835f9))
- Neutral names for the five-light start and its points ([0c03c61](https://github.com/element54/slotpilot/commit/0c03c61615dc3a9e99571ea7de8c65987814735a))
- **ui:** Link the extensions page's help to the open tab's handbook page ([e71e2ef](https://github.com/element54/slotpilot/commit/e71e2ef21c9ee2b80e3313a60952e459a4e24625))
- **store:** Let extensions be listed and edited at once on Windows ([dfff5fa](https://github.com/element54/slotpilot/commit/dfff5fafe8d0d6c66ba4e2a51bafcc459a9926a1))
- **ui:** Link the help of tabbed pages to the open tab's section ([46034cf](https://github.com/element54/slotpilot/commit/46034cfc373493d03d2e5503c3d52d208d8b79fd))
- **ui:** Show the next drivers' tires on a heat's finish screen ([b4a8709](https://github.com/element54/slotpilot/commit/b4a87091a4c84c40d454b4c7c1eefcb491e53312))
- **ui:** Insert a layout text's placeholder at the cursor ([b91f83b](https://github.com/element54/slotpilot/commit/b91f83b29c6480c621a99a66957dc72e6dff76ce))
- **ui:** Name the presets a package's views go from before deleting it ([064c3e5](https://github.com/element54/slotpilot/commit/064c3e5f90cce19762e2362bef2c4c9c7d9d7159))
- **ui:** Name the presets a package's themes go from before deleting it ([d18c8c4](https://github.com/element54/slotpilot/commit/d18c8c41ead5d146e76fe8b8af21763568ba84d0))
- **ui:** Colour the tires in race control's heat plan by the run's rules ([b44d689](https://github.com/element54/slotpilot/commit/b44d6891149dc8b56a928ca110b351fc49cb1c32))
- **server:** Check the login before reading large uploads and imports ([b811fcc](https://github.com/element54/slotpilot/commit/b811fcc15ec35dd6e86ae8b3f972873096750cc7))
- **server:** Take only a few guest sign-ups in at the same time ([a5f14d2](https://github.com/element54/slotpilot/commit/a5f14d23eaae3190cb35e79307d0a505054c4af3))
- **store:** Limit the entries of an imported result ([b93fb0c](https://github.com/element54/slotpilot/commit/b93fb0c6d53588c973168d9c7d2e9a6feb7b2713))
- **server:** Refuse to replay an overall result without its heats ([7265cb4](https://github.com/element54/slotpilot/commit/7265cb456ae5785e9758d11e291f478d253a7355))
- **server:** Resume after the last chaos switch only when race control could ([30ce217](https://github.com/element54/slotpilot/commit/30ce217d9db803749447daa934d78144d6e5f767))
- **server:** Forget the driver changes of a heat thrown away ([b573493](https://github.com/element54/slotpilot/commit/b57349317c84fc18f941156862a7804592a70efd))
- **server:** Keep journal entries a failed write could not store ([c875c68](https://github.com/element54/slotpilot/commit/c875c6859eb9cf1374301aae527874c93eaee22c))
- **server:** Save a result again on start whose penalty was not saved ([ea22e71](https://github.com/element54/slotpilot/commit/ea22e712f9506ca6cc543c13de93ec8ec7180d44))
- **core:** Place laps added by hand after laps driven on a tie ([86a8add](https://github.com/element54/slotpilot/commit/86a8add3852d6b4768f53cc70f7c3ec4f4b31132))
- **core:** Never let a car on a lane without a driver lead ([0483f7c](https://github.com/element54/slotpilot/commit/0483f7c1dae8506ca453dfac18252effd120f612))
- **cc-wiring:** Lower RTS before DTR when opening a serial port ([3a69bfd](https://github.com/element54/slotpilot/commit/3a69bfdd8917bfa1e410ee51aaf4a71878cffe95))
- **server:** Switch a relay lanes share by one rule in the service ([9115d95](https://github.com/element54/slotpilot/commit/9115d95c410c56c2cf2a413e8b302546e3ef1df5))
- **cc-legacy:** Keep every relay off until the service asks for power ([56f27a4](https://github.com/element54/slotpilot/commit/56f27a49745b399ba980aa7cc6fd22acf40c5367))
- **tray:** Tell a service that stops on its own to stop ([80246e8](https://github.com/element54/slotpilot/commit/80246e833e265b9141f066ac88814c56663a4a82))
- **ui:** Send the name of the next run again when it was dropped ([c9174f2](https://github.com/element54/slotpilot/commit/c9174f2d28bdc118896ca45b765d0b0d93104397))
- **ui:** Save a knock-out race profile whose hidden length is empty ([07c1651](https://github.com/element54/slotpilot/commit/07c16516fb9f45b4f35d93360e01a0122814aca2))
- **ui:** Let the layout editor's stale canvas take no edits ([6aa4c70](https://github.com/element54/slotpilot/commit/6aa4c70bb8d884edaa93250b6e8dddd51a147b69))
- **ui:** Keep the draft of a new design or layout when the language changes ([2de5856](https://github.com/element54/slotpilot/commit/2de585603579c4d47110cace024de27297d9e9e2))
- **ui:** Keep the lap chart's times on their laps after lap penalties and corrections ([fd5a010](https://github.com/element54/slotpilot/commit/fd5a010574417c404a299c8aeb74b5158858154d))
- **ui:** Show the new sign-up codes after the sign-up is opened again ([3931695](https://github.com/element54/slotpilot/commit/3931695a7a7ec5592c6c62b924e5daee6883df3f))
- **ui:** Name the record driver on the winner screen of a team race ([0e28d8d](https://github.com/element54/slotpilot/commit/0e28d8d142c77b38fabb7197e52c3ad862c32481))
- **ui:** Pick out the own row of a series by drivers or teams, as the series ranks ([55080b5](https://github.com/element54/slotpilot/commit/55080b556612e31e4c93d93e9ab740f4628a864b))
- **ui:** Keep the screen on in every race view ([3575ab6](https://github.com/element54/slotpilot/commit/3575ab66490dc61427ee043e8529f5d72661b202))
- **ui:** Treat a layout gone from the directory as the TV big screen in full ([eedff1d](https://github.com/element54/slotpilot/commit/eedff1d02d6561826e46934c07c6f4628d2ad657))
- **ui:** End the listeners a plugin's view or block forgot when it unmounts ([97b480f](https://github.com/element54/slotpilot/commit/97b480f095810257099dbab4d71bb24f24f1ab52))
- **ui:** Load the views of packages again after a failed load ([a3a108c](https://github.com/element54/slotpilot/commit/a3a108c0c6ae2c8191f4258a56b45bec23fb59a6))
- **ui:** Show a race event in the TV foot only once ([88a2ec8](https://github.com/element54/slotpilot/commit/88a2ec8563fb288ce00fc0afde34e2c6e76e8235))
- **ui:** Let the chronograph's watches tick only while a run is under way ([63aea45](https://github.com/element54/slotpilot/commit/63aea451126a952579f37a00f2ea3b066a550733))
- **ui:** Never cover a layout with the chaos button ([999b23f](https://github.com/element54/slotpilot/commit/999b23fdfedb658973bb306052675acea7d42343))
- **ui:** Compare the ghost's last lap only with the reference it names ([e0455c3](https://github.com/element54/slotpilot/commit/e0455c381244adcee248fd8102027f30d1010bbb))
- **ui:** Play no late start tone after a lost connection ([e1c52bf](https://github.com/element54/slotpilot/commit/e1c52bf08c38be1ef00a6f1600aa65f5c0b0833a))
- **ui:** Give the lane number of the lane choices one look ([02be687](https://github.com/element54/slotpilot/commit/02be687a6f66a0e6197cdfe2ae91a8beb48d41e1))
- **ui:** Number the cockpit's laps and time the chronograph's by the laps timed ([0f5421c](https://github.com/element54/slotpilot/commit/0f5421c0ac545869d956f1014c962b9a09150c04))
- **core:** Bound the laps a penalty takes off and add them up saturating ([abc156d](https://github.com/element54/slotpilot/commit/abc156da709ca1f068476b7c85b9a1cd2cd4cb89))
- **store:** Leave the reaction times of imported results out of the statistics ([4cadb89](https://github.com/element54/slotpilot/commit/4cadb89e2735fca20acb0b648d7cc86b95c190ea))
- **store:** Run only the plugins approved and undo an upload the database refuses ([5021ef4](https://github.com/element54/slotpilot/commit/5021ef479e443ea97cb0dba191a937a3d5b60539))
- **store:** Put back only a package whose replace a crash cut off ([f35a4aa](https://github.com/element54/slotpilot/commit/f35a4aaa9fefbdb05732a06d470c37965e0a9ff5))
- **store:** Sync a restore and a package import to the disk before the old goes ([07de564](https://github.com/element54/slotpilot/commit/07de56479017fbf8dd5075a648c80d7e7ccb885c))
- **server:** Let forms on the app's pages send only to the service ([fdbb7f2](https://github.com/element54/slotpilot/commit/fdbb7f2570435b3182b660b7fb4e203735dc97f5))
- **server:** Limit what a WebSocket client may send to 64 KiB ([172f6fd](https://github.com/element54/slotpilot/commit/172f6fd7c3ce7926c87114be7c9c4b8a98e576d1))
- **server:** Keep a plugin's reports on one line of the service's log ([6c5be30](https://github.com/element54/slotpilot/commit/6c5be306f0deb6dc63ada166ddea6522a6aab653))
- Refuse Windows device names in package paths ([21461d6](https://github.com/element54/slotpilot/commit/21461d696ff628e76a0c45c17ee474f2d72f28c3))
- **server:** Skip the live tick's missed ticks instead of catching up ([9bf6a05](https://github.com/element54/slotpilot/commit/9bf6a05e3eb0f9b1eb8395414062bf9e315b938f))
- **server:** Keep a race that ends during an automatic backup noted ([ef44285](https://github.com/element54/slotpilot/commit/ef442854636066254ca503bcce336f2f6e2264a1))
- **server:** Put the data back when a restored database does not open ([2d904a3](https://github.com/element54/slotpilot/commit/2d904a30572b4565c5783ac14d11102da41dfb70))
- **server:** Wait at most 3 s for blocking jobs when stopping ([f674085](https://github.com/element54/slotpilot/commit/f6740850382e9f91382b52e299e1626501daa478))
- **server:** Drop penalties waiting for a start once the run is left ([79236b2](https://github.com/element54/slotpilot/commit/79236b20d85e3ae1a859c7b3c0b8c78151fb082c))
- **server:** Show the countdown called off by a refused command ([3a1a9fc](https://github.com/element54/slotpilot/commit/3a1a9fcdcd877626a1bffb580c6cdf0aafb37620))
- **server:** Show no pit stops in setup ([c644db2](https://github.com/element54/slotpilot/commit/c644db26a434c7d707d76e5b26e7625b5f453eb8))
- **server:** Keep no name for a run whose start was refused ([86497f7](https://github.com/element54/slotpilot/commit/86497f7feb5ce3dfae174a92023f3299f16d55c7))
- **ui:** Show the firmware check of the image chosen last only ([4b6fdfd](https://github.com/element54/slotpilot/commit/4b6fdfd367f531efb2fb81658e00df472cda4db7))
- **ui:** Keep the firmware update off while another program's configuration is in force ([b9ea53d](https://github.com/element54/slotpilot/commit/b9ea53d1c373192c7c6a375c05d3864b251ac406))
- **ui:** Ask before a device with start lights at its outputs becomes an LED start light ([640dbe4](https://github.com/element54/slotpilot/commit/640dbe444f3799c98511bbdf6f8cd93ca23f6be9))
- **ui:** Keep naming the files an import of profiles refused ([49022d9](https://github.com/element54/slotpilot/commit/49022d9eabae688e76a84518ad5032085266d69d))
- **ui:** Take no input in an editor while it saves ([55b5fd0](https://github.com/element54/slotpilot/commit/55b5fd07307498aeb09db32a4c72db4d93852a4e))
- **ui:** Let late answers on the results page change only the result they belong to ([c4b8573](https://github.com/element54/slotpilot/commit/c4b8573c9004e2764537cd71e235bfc1006be97d))
- **ui:** Keep a package folder under a built-in theme's id apart from that theme ([f56f71d](https://github.com/element54/slotpilot/commit/f56f71dde7e7c78730a7bdb779e798226d7b1842))
- **ui:** Take one theme choice at a time ([62d6cb6](https://github.com/element54/slotpilot/commit/62d6cb62e340b0b4e11e720f3c4f77864bab5178))
- **ui:** Say that a package is there when approving its plugins fails ([116683a](https://github.com/element54/slotpilot/commit/116683aef9bcde05086a5f015f32576cc41e8b90))
- **ui:** Follow a lowered role and ask before lowering one's own ([1305eb5](https://github.com/element54/slotpilot/commit/1305eb5bc303a060da37045939181612b1117c25))
- **ui:** Show the new name of the run under way in race control's bar ([267b693](https://github.com/element54/slotpilot/commit/267b693c9e2375807ae160bf8a5d3d4f62637e5b))
- **ui:** Give the editors' frames and the results page's error the shared look ([7ff4bc3](https://github.com/element54/slotpilot/commit/7ff4bc37950075d5dc6f1a9cec8856890c5c29ec))
- **ui:** Show the lane swatch on the interface's sample page ([a922215](https://github.com/element54/slotpilot/commit/a922215bfb0406e6dd45d96d97bca10c63bc4601))
- **cc-osrp:** Take in an OSRP event that cannot be read as one lost ([5ebda9c](https://github.com/element54/slotpilot/commit/5ebda9cd3a6f04ed8a804fae2bf33fad49bbc50d))
- **cc-osrp:** Name what a pin cannot do from the line refused ([9d1aa49](https://github.com/element54/slotpilot/commit/9d1aa4980510ce23d70e9d40c29585c4ce324a7a))
- **cc-osrp:** Reach a remembered Bluetooth peripheral again within seconds ([f1c0a51](https://github.com/element54/slotpilot/commit/f1c0a51ba5fda1c5894688702aa2bf72705f4944))
- **cc-legacy:** Keep the Due's polls in step after a late answer and pass a late event on ([d944daf](https://github.com/element54/slotpilot/commit/d944dafe724efb1a87afbeebad393da2dede8929))
- **cc-legacy:** End the Due's connection when its clock goes back ([d767d03](https://github.com/element54/slotpilot/commit/d767d034135b36c23201f1aad298437d5183dd11))
- **cc-legacy:** Wait on closing until a Due poll can have ended ([2935717](https://github.com/element54/slotpilot/commit/2935717140704c6f9de74dbaa6b9a5e964128de8))
- **cc-legacy:** Drop an answer of the USB-Box left by a timeout ([70098fc](https://github.com/element54/slotpilot/commit/70098fcac0c337f9ec063cfbf94ee8edcc818e7e))
- **tray:** Answer a --quit at once while another question is open ([4727e58](https://github.com/element54/slotpilot/commit/4727e586a12c85487e0bba47f1e0316348f940e9))
- **tray:** Take a question in a notification left unanswered as no ([9ae459f](https://github.com/element54/slotpilot/commit/9ae459f27345951cc5001a9b64201e3cf4de7082))
- **tray:** Watch the login session again after a D-Bus failure ([9939fa1](https://github.com/element54/slotpilot/commit/9939fa1d0e294182522502584fbd1cdcecad04af))
- Hold penalty names to 60 characters in the service too ([3bda151](https://github.com/element54/slotpilot/commit/3bda15141708af0307ccf0b143c2e2f93f0b03fd))
- **ui:** Ask for the password again after a refused login ([8a8f4e5](https://github.com/element54/slotpilot/commit/8a8f4e5b68d287b99b0bf0d0639070e48ed472d4))
- **cc-carrera-cu:** Note why the connection ended before its events end ([396f617](https://github.com/element54/slotpilot/commit/396f617dec7f778169fc987b10353c155d237df0))

## [0.1.0] - 2026-12-17

First release. SlotPilot is an open-source race management system for slot-car tracks: one local service counts the laps, and race control, the displays and the drivers' phones open it in a browser on the same network, with no cloud.

### Racing

- Practice, qualifying, lap and time races, mini, knock-out and consistency races, races in heats with lane rotation, and tournament brackets.
- Race control in the browser: start lights as in Formula 1 with false starts, pauses, chaos, track power, penalties and lap corrections.
- Fuel and pit stops, tire wear and rain; drivers, cars and teams that hand their car over.

### Race views

- A TV big screen, a timing tower, driver cockpits, three analog designs (sports gauges, chronograph, vintage board), a phone view and a chaos button, light or dark, opened by link or QR code without a login.
- A winner screen, presets for each display, and spoken announcements and tones with voices made offline.

### Results and statistics

- Every run is saved with all its lap times, to print, export as JSON or CSV, analyse and replay; a run survives a crash of the service.
- Track records, statistics per driver, certificates in five designs, race series with points and race evenings from a template.

### Guests and users

- Guests sign themselves up by QR code on their own phone; race control accepts them.
- Spectators and drivers need no account; users log in as race control or administrator. API tokens give other programs the HTTP and WebSocket API.

### Hardware

- 1 to 16 lanes on the Legacy USB-Box, the Legacy Arduino Due, OSRP devices over USB, the network or Bluetooth LE, or a Raspberry Pi's own pins; LED start lights over Adalight; a simulator for trying it all without a track.

### Operations and platforms

- Installers and packages for Windows, macOS, Debian, Ubuntu, Raspberry Pi OS, AppImage and Arch Linux, and archives; a tray on the desktop or a system service without one.
- Backup and restore, also automatic; the browser UI in English and German, with the handbook built in.

The [handbook](https://element54.github.io/slotpilot/) describes it all.

[0.2.0]: https://github.com/element54/slotpilot/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/element54/slotpilot/releases/tag/v0.1.0

