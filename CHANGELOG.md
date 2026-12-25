# Changelog

All notable changes to SlotPilot are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
It is generated from the commit messages with [git-cliff](https://git-cliff.org) (`git-cliff -o CHANGELOG.md`).

## [0.3.0] - 2026-12-25

The data of an earlier race program can be imported; a log keeps every lap driven; and race control gets a new Race page, ready buttons at the track and the metre lap. A summary by area, then every change since 0.2.0.

### Racing

- The metre lap: a time race can end the moment its time is up, with the track power off, and race control enters how far each car got on its last lap.
- Change the laps or the duration of a run in setup, without another race profile.
- Ready buttons at the track: each driver says when they are ready, before a race and before each heat; if you like, the start buttons wait for everyone.
- Rain without tire wear: every car has slicks or rain tires, and the race views show in red who drives on the wrong ones.
- A new layout of the Race page: setup in two columns, and penalties and corrections right at the driver's row.

### Drivers and guests

- Type a guest's name on a lane, without making a driver first; guests are listed apart from the regular drivers and can be cleared up together.
- An optional birth date tells drivers of the same name apart: race control sees it, others at most the year, and only where a name appears twice in a run.

### Race views

- Lane boards, a new race view with every value of a lane in a field of its own.
- With few lanes the race views fill more of the screen, and lists grow with their field in race views of your own too.
- The chronograph runs with the lap under way at once, and the podium shows every driver's metre lap.

### Results and statistics

- Data import: results, laps, drivers, cars, tracks and more of an earlier race program, with a preview, a backup before it and a way to undo it.
- The lap log keeps every lap driven on the track, also those of discarded runs and those driven while no run is under way, and names lanes whose sensor or minimum lap time to check.
- How much went on at the track, on the new Activity tab of the statistics: laps, race days, distance, winning streaks.
- Fun facts and a quiz question from your own results in the slide show.

### Hardware

- The Bepfe-Impulselektronik, a box with a light sensor and a power relay per lane. It is built against a simulated box and **not yet tried on a real one**.
- Race control sees within seconds that the connection to a device broke and is being made again, while the race goes on.
- Firmware updates of OSRP devices are sent faster and show their progress throughout.

### Operations

- Check for a new version on the Service page: SlotPilot looks only when an administrator asks, and installs nothing by itself.
- A diagnostics package to attach to a bug report, with names and addresses replaced.

### Not yet tried on a real track

These were tried in tests, on the simulator or on a single board only; [tell us](https://github.com/element54/slotpilot/issues) how they do on yours: ready buttons in a race, tire types in the rain without tire wear, the lap log with cars driving, the notice of a broken connection, and the faster firmware updates.

### Upgrading from 0.2.0

Install 0.3.0 as you installed 0.2.0; the database, profiles and settings carry over, after a backup of everything. From 0.1.0 you can update directly too. The [updates page](https://element54.github.io/slotpilot/latest/operations/updates.html) of the handbook has the details. What changes for you:

- Log files written by 0.1.0 and 0.2.0 may hold a Wi-Fi password sent to an OSRP device that did not answer. Look through old log files before you pass them on.
- What development builds before 0.1.0 left (databases, backups, drivers files of versions 1 and 2, interrupted runs, track profiles with `watchdog_s`) is no longer read; update such an installation through 0.2.0 first.
- Programs that use the HTTP API: the number of a lap in the records and ghost laps is `null` if it is not known. See also the entries marked **BREAKING** in the list below.

### All changes

#### Added

- **core:** Tires that only have a type, for rain without tire wear ([b1a2190](https://github.com/element54/slotpilot/commit/b1a2190c6fd514d5474aac923a364c5f2657d6b0))
- **store:** Rain gives every lane a tire type, with its change time and penalty in the rain section ([c141436](https://github.com/element54/slotpilot/commit/c14143695838b2624f09a6a0826c428e159d8a98))
- **server:** Tires without wear in the race views, results and replays ([2e9710d](https://github.com/element54/slotpilot/commit/2e9710d37a9b54f9575d5e1a50e2b4048e1057d5))
- **ui:** Tire type per lane while rain is on, red while wrong for the weather ([6df306f](https://github.com/element54/slotpilot/commit/6df306f23bde6090489a899e9036f3a191c863a9))
- **core:** Time races that end at once and are decided by the metre lap ([0d341ef](https://github.com/element54/slotpilot/commit/0d341ef965133175dbce4c1b16cdefbcd5e30d0b))
- **store:** Race profiles choose the metre lap, results keep it ([6f28df5](https://github.com/element54/slotpilot/commit/6f28df5731c8f7873322a932e78f1c9b3c962b8d))
- **server:** Wait for the metre laps with the power off ([9535c87](https://github.com/element54/slotpilot/commit/9535c874ca08f6e7e7d7717f3e115741757ad223))
- **ui:** Choose in the race profile how a time race ends ([d11627e](https://github.com/element54/slotpilot/commit/d11627eaa74749f073de1ebedf47dea3aaff0e53))
- **ui:** Enter the metre lap and show it beside the laps ([f9b5632](https://github.com/element54/slotpilot/commit/f9b5632e61f6177b7b6cde024fc495cfc4fc3beb))
- **ui:** Fill the TV big screen's lane cards with few lanes ([52229d7](https://github.com/element54/slotpilot/commit/52229d7e3f6e2b389b99704822bc142304a2929a))
- **ui:** Let the timing tower's rows grow with few lanes ([3fad408](https://github.com/element54/slotpilot/commit/3fad4088294fd51f8d2220704c100cddc01d687c))
- **ui:** Show every podium driver's metre lap, not only the winner's ([924bdc9](https://github.com/element54/slotpilot/commit/924bdc9014806253252a8c62a21334d133ec897f))
- **ui:** Fill the room of few lanes on the vintage board and the chronograph ([6cf0b01](https://github.com/element54/slotpilot/commit/6cf0b01714649195ce8aa2ab994cf85d36d3e076))
- **ui:** Show the rain beside the race clock and widen the starter layout's cards ([289b449](https://github.com/element54/slotpilot/commit/289b449834c29c10808a18ab5fd4d6d437096ca0))
- **ui:** Lay out the driver cockpit by the screen's shape ([ec7d196](https://github.com/element54/slotpilot/commit/ec7d196bf589b59828999a6464ed771760d2f607))
- **ui:** Show the weather once in the driver cockpits ([6655030](https://github.com/element54/slotpilot/commit/6655030a55eec83aa62aa20dbfa6edb6139b96ad))
- **ui:** Keep the standings beside the lane cards in the starter layout ([3597e6c](https://github.com/element54/slotpilot/commit/3597e6c853ddcc124d74ff1a291dac8c87661f49))
- **core:** Tell how long a race's lap under way has run ([fc9de69](https://github.com/element54/slotpilot/commit/fc9de69fa3cee5aa30bea92aa1bd28ccaaa6f907))
- **server:** Send the lap under way of races in the snapshot ([b392f4a](https://github.com/element54/slotpilot/commit/b392f4af4d8394782e73a218816a683c229691b0))
- **ui:** Let the standings block grow with the height of its field ([5ac1422](https://github.com/element54/slotpilot/commit/5ac1422689dc519206fec988182405d1f3a20ccd))
- **ui:** Put the standings in two rows in tall fields and let every list grow ([862e513](https://github.com/element54/slotpilot/commit/862e5131a189c8fab2c00e98b69675144d4c0974))
- **ui:** Give the other lists two rows a line in tall, narrow fields ([4a85ccb](https://github.com/element54/slotpilot/commit/4a85ccb30d589dce8b92d8de7a99a525a09c83ed))
- **store:** Ready buttons in track profiles and starting when all are ready ([fc60e9e](https://github.com/element54/slotpilot/commit/fc60e9efb85b44d320abf0fc3714b4b1de09e571))
- **cc-wiring:** Ready buttons reported once per press ([0582ede](https://github.com/element54/slotpilot/commit/0582edeb43d2ce9a77eeb3032a034dc059c12892))
- **server:** Ask who is ready before a race and each heat ([a72c775](https://github.com/element54/slotpilot/commit/a72c775529db2ef7fb530f1978ae8701dca0aca9))
- **ui:** Ready buttons in the editor, race control and the race views ([fd0af96](https://github.com/element54/slotpilot/commit/fd0af9639f4ff0a2a51dd52b91e048199198035a))
- **store:** Change a race profile's lengths on a copy of it ([24f071a](https://github.com/element54/slotpilot/commit/24f071aa0c2912aeedf0e8ad77fc9b31bacaf358))
- **server:** Change the length of the race profile in setup ([65e00ff](https://github.com/element54/slotpilot/commit/65e00ff54a63ae39ff13c4e7de9489dfbfba5a0f))
- **ui:** Change the length of the run in race control's setup ([ae3d414](https://github.com/element54/slotpilot/commit/ae3d4144f6cbd8d581e63fba8303f2346d7ec439))
- **ui:** Two columns for race control's setup ([03cca49](https://github.com/element54/slotpilot/commit/03cca49d29ff0465013906754b3bcb047435dd36))
- **ui:** Lay out the race page during a run in two columns ([56372a8](https://github.com/element54/slotpilot/commit/56372a88d12d9d2d8ae80ca5455179f1c2cd6a28))
- Give drivers an optional birth date that tells namesakes apart ([6afd8df](https://github.com/element54/slotpilot/commit/6afd8df007d4709e93e884c67ef6f8fb20914497))
- **ui:** Tell drivers of the same name apart ([e49c054](https://github.com/element54/slotpilot/commit/e49c0549cadce4d0674f7211eb806974cfaf2c1b))
- Mark drivers as guests ([ae4c9b4](https://github.com/element54/slotpilot/commit/ae4c9b424ccaf7418d4701ba757d2967f9cf3bf9))
- **ui:** Enter guests by name in setup ([cead97a](https://github.com/element54/slotpilot/commit/cead97a0cb352328aa42d2972a0f247aa32f75d0))
- **server:** Check for a new version when an administrator asks ([98b8b16](https://github.com/element54/slotpilot/commit/98b8b16443c8febe7eedc14f587f19b1f871ca56))
- **ui:** Look for a new version on the service page ([c146720](https://github.com/element54/slotpilot/commit/c1467202826289b44f94aedb73c51fadecf29c2c))
- **server:** Give the snapshot the track record and the best lap's number ([0f6b701](https://github.com/element54/slotpilot/commit/0f6b7017be3063b823ff7a43c9e51fbf78fd74fa))
- **ui:** Add the lane boards, a race view with every value per lane ([ac7d9d1](https://github.com/element54/slotpilot/commit/ac7d9d1ac538c87ae40be371c96b459fcb08e960))
- **ui:** Say that the Control Unit was not tried on real hardware ([4d5d44c](https://github.com/element54/slotpilot/commit/4d5d44c8b545300748dcf7dc995ef6e02945e191))
- **ui:** Say that the Legacy Arduino Due was not tried on a real track ([41a23cd](https://github.com/element54/slotpilot/commit/41a23cd8cde1c2a9b20cc0766d3d4145c38556da))
- **server:** Find the pins of an OSRP device by its serial port ([b7b1109](https://github.com/element54/slotpilot/commit/b7b11099c3d66de4b71ecd0d7e74f0e0a9e6e607))
- **server:** Offer a diagnostics package for bug reports ([ef7f5c2](https://github.com/element54/slotpilot/commit/ef7f5c2d207dd6f8eee2a6b2ed6ca78ff39c1242))
- **ui:** Download the diagnostics package on the service page ([b935865](https://github.com/element54/slotpilot/commit/b935865f5aaff8484e0bc3517aeb5c918cb4387c))
- **cc:** Let a connector report a break it is bridging ([d8f9c46](https://github.com/element54/slotpilot/commit/d8f9c4623050fd6f48a008cad696153d4db54e26))
- **server:** Show a broken connection while it is made again ([c561903](https://github.com/element54/slotpilot/commit/c561903e11572227a5eef9c3af324c724e3876df))
- Keep every lap in a lap log ([1e4c556](https://github.com/element54/slotpilot/commit/1e4c556376dd8b12aa70e1231ef7e55219c3c175))
- Log the laps driven without a run ([11d4d88](https://github.com/element54/slotpilot/commit/11d4d884cd4a1cdfdf200967dfdc8318408143d4))
- Read the lap log over the API and delete periods from it ([b61aa28](https://github.com/element54/slotpilot/commit/b61aa2854b2426a1eb9f60ad2caed8b6990f8b08))
- **ui:** Show the lap log to race control ([3f2ac95](https://github.com/element54/slotpilot/commit/3f2ac95d0bbb677770fc819929800c5c49ad2639))
- **import:** Read the data of other race programs into one model ([5d07e22](https://github.com/element54/slotpilot/commit/5d07e224b09cebbe79526e4c43d966edc36f3e8f))
- Tell results of the track's own past apart ([43c8858](https://github.com/element54/slotpilot/commit/43c885832d76d842c982344439ff6c38bd8087c8))
- Bring the data of another race program into the database ([70f756f](https://github.com/element54/slotpilot/commit/70f756f2bbba6ef213b5fedf62e6f402f5283824))
- Import the data of another race program over HTTP ([a4a5945](https://github.com/element54/slotpilot/commit/a4a5945b3dfd28d03ba0f0c85b477ef72602440c))
- Name the winning team of a result without known drivers ([2be8a27](https://github.com/element54/slotpilot/commit/2be8a271326e62b568385b781749fceb7cb1919c))
- **server:** Give the UI the limits of an import's upload ([672dddc](https://github.com/element54/slotpilot/commit/672dddc682727fa9200051fae3d49ea55236e587))
- **ui:** Import the data of another race program ([ec07262](https://github.com/element54/slotpilot/commit/ec072623bc6ac5fa6466602e653af24c64a9fb72))
- Say that a driver is unknown and mark imported results ([a8bb52e](https://github.com/element54/slotpilot/commit/a8bb52e2aae54df0cf4a0c9ee4488494670bf15b))
- Filter the statistics by this and last month or year ([2061996](https://github.com/element54/slotpilot/commit/2061996e76df9e2343c1332869f2467565675186))
- **store:** Count how much went on at the track ([61cde18](https://github.com/element54/slotpilot/commit/61cde18c102310d0a5a94c2b4c5f460552e15cc6))
- **server:** Serve the track's activity to everyone ([e5cb015](https://github.com/element54/slotpilot/commit/e5cb01540adee9d2df4838a72e51f84fcef1be42))
- **ui:** Offer this month, last month and last year in the statistics ([34ed5c0](https://github.com/element54/slotpilot/commit/34ed5c07778665aab7975728a5059260c6659659))
- **ui:** Show how much went on at the track ([e88242d](https://github.com/element54/slotpilot/commit/e88242d50ed84aec9b26edd9d910e25fe3e2b0b1))
- **store:** Find fun facts in the results and the lap log ([c82a4f7](https://github.com/element54/slotpilot/commit/c82a4f731ffe254da17df9f5bcba137d12514d23))
- Show a fun fact in the slide show ([eadd583](https://github.com/element54/slotpilot/commit/eadd583a17e66090dc1e009fb98a467f5c21e7dd))
- Fun facts of races driven with SlotPilot ([c12754d](https://github.com/element54/slotpilot/commit/c12754d984f7f20635ce7ca56088a58a4bb515c9))
- Quiz question in the slide show ([5ba23f7](https://github.com/element54/slotpilot/commit/5ba23f74948507beb1a44e78020c0a216a8b1a4c))
- **BREAKING:** Name the Cockpit-XP connectors in track profiles and the API ([8b91e00](https://github.com/element54/slotpilot/commit/8b91e00489cf5d14e5e735f8437e01885d582804))
  - The API reports the kinds cockpitxp_arduino_due and cockpitxp_usb_box instead of legacy_arduino_due and legacy_usb_box, and SlotPilot 0.2.0 cannot read a track profile with such a device saved by this version.
- **ui:** Say that SlotPilot is independent where a maker's device is chosen ([d0b600d](https://github.com/element54/slotpilot/commit/d0b600d0b2cef20052ecbb04a503003f708d90b9))
- **cc-bepfe:** Commands and messages of the Bepfe-Impulselektronik ([0a99f27](https://github.com/element54/slotpilot/commit/0a99f27acd67ed367b324ff3dcd13c342a536602))
- **cc:** Let a controller say its track power is bypassed ([5daeb36](https://github.com/element54/slotpilot/commit/5daeb36656b9fa6b8dbce9c37a9ca54aa671b54a))
- **cc-bepfe:** Connect a Bepfe-Impulselektronik ([fe218e5](https://github.com/element54/slotpilot/commit/fe218e5dad03fba9e5148661734da2ab34717eed))
- **cc-bepfe:** Show green at a start without reds ([bfa1a61](https://github.com/element54/slotpilot/commit/bfa1a6133025454954ad6ae53e3594b818ef317f))
- Race on a Bepfe-Impulselektronik ([a5b477a](https://github.com/element54/slotpilot/commit/a5b477ad057e86cd51b019f7136e364263a12390))
- **server:** Say when a device cannot take the track power ([3d9115e](https://github.com/element54/slotpilot/commit/3d9115e42c1c6f0d157c2747e5a32e7f212b5d53))
- **server:** Log what a Bepfe-Impulselektronik says in the connector test ([250851b](https://github.com/element54/slotpilot/commit/250851b70e227fdf033eb34ad50a83e5c9b9fa48))
- **ui:** Warn while a device cannot switch the track power off ([4c09269](https://github.com/element54/slotpilot/commit/4c0926939730ab818f2db939709eeea46cea523c))
- **ui:** Offer the Bepfe-Impulselektronik in the track profile editor and the connector test ([e575a02](https://github.com/element54/slotpilot/commit/e575a02103c4c387ea978d8380a2074cec949e9a))

#### Changed

- **store:** **BREAKING:** Refuse drivers files and track profiles from before 0.1.0 ([336551f](https://github.com/element54/slotpilot/commit/336551f34797de2406035e57fcae74f430e14408))
  - Drivers files of versions 1 and 2 and track profiles with `watchdog_s` are no longer read.
- **server:** **BREAKING:** Continue no runs journaled before 0.1.0 ([2f344ce](https://github.com/element54/slotpilot/commit/2f344cef6881cc4de7d385139067e4392337c3f5))
  - A run interrupted under a version before 0.1.0 can no longer be continued.
- **store:** **BREAKING:** Start new databases where 0.1.0 left off ([814cc3b](https://github.com/element54/slotpilot/commit/814cc3bd668b63af5cc17d838abc0d36c9c4531a))
  - Databases and backups of versions before 0.1.0 are no longer brought up to date; start 0.2.0 on them first.
- **cc-osrp:** Send the next block of an update as soon as the last is answered ([370cc1a](https://github.com/element54/slotpilot/commit/370cc1a8b215b6de0a58ade5a32056d76e354fcc))
- **BREAKING:** Name three changes of the API since 0.2.0 ([745299e](https://github.com/element54/slotpilot/commit/745299e02586df9c8fe0807216b5ee313fa1d075))
  - `POST /api/series/{id}/import` answers 409 `ambiguous_driver` when a name may be several drivers instead of taking the first, drivers files are written in version 4 instead of 3 (3 is still read), and `key` of a team put together for a race in the overview of `GET /api/evenings/{id}` is made of its drivers' ids instead of its name.

#### Fixed

- **core:** Commands judge a race by its state before the time-up of a metre lap ([c0c5dfd](https://github.com/element54/slotpilot/commit/c0c5dfdb9dbdf96ce57db8a51428ffb806f4f008))
- **ui:** Time the chronograph's lap under way at once from the snapshot ([bfc93c6](https://github.com/element54/slotpilot/commit/bfc93c65b907ed3888150502175d1845812414b1))
- **ui:** Fit the cockpits' cards instead of cutting them off ([1bb1be1](https://github.com/element54/slotpilot/commit/1bb1be1d0ec5283246e37a8a0651008c761b4950))
- **ui:** Time the chronograph's lap under way at once in races too ([6e88d56](https://github.com/element54/slotpilot/commit/6e88d56b50d8c82f6d6461d007c48b6a6c3a634e))
- **server:** A lane given another driver and back waits for its button again ([bb4cc1e](https://github.com/element54/slotpilot/commit/bb4cc1e924aa94ef69cd0c86508952aab2284639))
- **ui:** Race views mark who is ready only before a race, not between heats ([fe8979a](https://github.com/element54/slotpilot/commit/fe8979a049f3a1a888fc051c743e1dec5c1608af))
- **ui:** Race control's ready list names a team lane by its team ([4d9baa0](https://github.com/element54/slotpilot/commit/4d9baa0a109f378ef50080dedbab5a8ec08f6587))
- **server:** A continued run of another race profile drops the lengths set in setup ([0d8f773](https://github.com/element54/slotpilot/commit/0d8f773eb814c9d37f83305baf90bbfadd96ed3c))
- **server:** A length of a kind not chosen keeps a restart a restart ([65d79e1](https://github.com/element54/slotpilot/commit/65d79e1b6f8d19285eed8b113202e710b91697a9))
- **ui:** A refused length in setup shows the length in effect again ([b7921a1](https://github.com/element54/slotpilot/commit/b7921a14f7e0d96bcc2fc96f5fae867f98115700))
- **ui:** Show the series and its round in setup without cutting them off ([4a2fc36](https://github.com/element54/slotpilot/commit/4a2fc36b0f7785bf09160193d0882f3183a04a62))
- **ui:** Show the whole kind of correction in the form beside the standings ([847b41a](https://github.com/element54/slotpilot/commit/847b41a968490141ee955ba71d7ba2fdd4c6b584))
- **ui:** Keep the buttons at the standings' rows in view at every width ([426ebd0](https://github.com/element54/slotpilot/commit/426ebd030f9354970eadfea2f60c304026abdd53))
- **ui:** Lay out the import's open choices and long names ([cf7dac4](https://github.com/element54/slotpilot/commit/cf7dac4326183576d4136bd0dff493660c5d0ae1))
- **ui:** Make room for the year in the penalty and correction forms ([179dc38](https://github.com/element54/slotpilot/commit/179dc38fa29c5014b3276d5724c194be7481779d))
- **ui:** Keep the guests' tools and long names in shape ([7f904d0](https://github.com/element54/slotpilot/commit/7f904d0642d0d43700b9d430e379f40dba1cdcb4))
- **ui:** Show whole photos on the lane boards ([046bff2](https://github.com/element54/slotpilot/commit/046bff2314b372491aab9c03f40b02ecea5e064d))
- **ui:** Keep long numbers inside the winner screen ([dd09f5c](https://github.com/element54/slotpilot/commit/dd09f5cb6a5c1a88b2081a32037da17c0be9fe17))
- **ui:** Keep tank, tires and long numbers inside the heat's finish screen ([cd083b6](https://github.com/element54/slotpilot/commit/cd083b6cdaced9cb2e16587ca2fcdf11f43fbd25))
- **ui:** Keep the result lists in columns without CSS subgrid ([e7de42a](https://github.com/element54/slotpilot/commit/e7de42a1c7ff6bbc4a50b6965ed68a8879b39200))
- **ui:** Offer Rename for every OSRP device ([8d200d0](https://github.com/element54/slotpilot/commit/8d200d070211bc80866402c47dfe98a2d39992fc))
- **server:** Have the OSRP devices page let go of a device under test ([b8a59bb](https://github.com/element54/slotpilot/commit/b8a59bb6ddb189d70ef394dbf7fba52c01bc8257))
- **ui:** Offer the pins of a serial OSRP device in a new track profile ([fcb07bb](https://github.com/element54/slotpilot/commit/fcb07bb4faa6e3132bd43926d1a607dc94647dd9))
- **cc-osrp:** Keep a setting's value out of the log when the device does not answer ([381ab79](https://github.com/element54/slotpilot/commit/381ab79d20b77b8e78e7772ec333af6068a09099))
- **server:** Replace the names of OSRP devices in the diagnostics package ([94802c2](https://github.com/element54/slotpilot/commit/94802c2817e9d583d4651840d202b3c823e18a40))
- **ui:** Say which names may remain in the diagnostics package ([79bbc78](https://github.com/element54/slotpilot/commit/79bbc787108728e4dffdde14aee324f89f9bda1a))
- Show how a firmware update stands while the device is gone for it ([418f377](https://github.com/element54/slotpilot/commit/418f377e40b395e6c378308fa0282624dc71545d))
- **cc-osrp:** Give a broken connection up on time ([74f5bd8](https://github.com/element54/slotpilot/commit/74f5bd8a55c535ab2c4fff7bcf2908627770b4f0))
- **server:** Keep the laps thrown away while the lap log fails ([d4dee21](https://github.com/element54/slotpilot/commit/d4dee21bffb1aac467e937c362b25f1201bbf929))
- Count the heats of an imported race day for its series ([d19753f](https://github.com/element54/slotpilot/commit/d19753f7b8e9407cdc5aa45fc2a2f848adac882c))
- **BREAKING:** Count best laps that imported results only name ([932e742](https://github.com/element54/slotpilot/commit/932e74260fc57415b39d8320bc5aa4bd02712df6))
  - `lap` of the records' laps (`GET /api/records`, `/api/slideshow`) and of the ghost laps (`GET /api/records/ghosts`) is `null` if the number of the lap is not known.
- **store:** Keep a best lap an import names over penalties and corrections ([4056a3e](https://github.com/element54/slotpilot/commit/4056a3e4f34451690599fd534122b8612cec0903))
- Leave implausibly short imported best laps out of the statistics ([91abbd3](https://github.com/element54/slotpilot/commit/91abbd359dc01b303a83c1ef3d23d53d69e5e822))
- **import:** Read SQLite files at relative paths and paths with a backslash ([797e6a5](https://github.com/element54/slotpilot/commit/797e6a596e99bf700447cacd893634beb5c4df52))
- **cc-bepfe:** Send again what the box refused ([451bd62](https://github.com/element54/slotpilot/commit/451bd62fe2298eff53ac5524782b9509036fe264))
- **ui:** Give the connector test's fields room for their longest choices ([0958a53](https://github.com/element54/slotpilot/commit/0958a5352079cb0b1fdde67026b60fd9381f8f3b))
- Show what a running connector test was started with after a reload ([3561c26](https://github.com/element54/slotpilot/commit/3561c26118ec4423e14abbae879cf27216924514))
- **ui:** No "(not finished)" in the result of a race with the metre lap ([5ad01c2](https://github.com/element54/slotpilot/commit/5ad01c25eda44891fd75e3c0ea257970d52e4069))
- **ui:** Tell drivers of the same name apart on the slide of the latest races ([272ee10](https://github.com/element54/slotpilot/commit/272ee1053c7f3e773ed41ba67d05a094f2e5cc91))
- **ui:** Use the usual German words for track power, backup and series rounds ([0608154](https://github.com/element54/slotpilot/commit/06081546d5efd1e832e8af84d8dafff725faed40))
- **ui:** Show the caption of the race clock in full in a low field ([8bacb3e](https://github.com/element54/slotpilot/commit/8bacb3eb89175301258caa363f52b58382fdd338))
- **ui:** Keep the lights of a pause off the race clock on a phone ([adf0ea7](https://github.com/element54/slotpilot/commit/adf0ea7fd595070bccdb63e61a59c20eb5f6795d))
- **ui:** Fit the connector test on narrow phones ([b70de30](https://github.com/element54/slotpilot/commit/b70de30a85d6b5624c8e9953ef6663c67587ea86))
- **core:** Count a lap driven before the time ran out in a race ending with the metre lap ([027f8d4](https://github.com/element54/slotpilot/commit/027f8d433ada1b48f42797e06107164443cdf21a))
- **server:** Let a race start at once while a data import is tried out ([8eed018](https://github.com/element54/slotpilot/commit/8eed0182c52f7e093f791534c23366ad75ea42ed))
- **server:** Keep a driver's birth date when a change does not mention it ([d8c51fd](https://github.com/element54/slotpilot/commit/d8c51fd45e78ba34fc5d20a17348913fbd7da383))

#### Security

- **ui:** Security update of the HEIC decoder for photos ([59ad467](https://github.com/element54/slotpilot/commit/59ad46725d61c5d8db49061b0cfa9715ba844ad4))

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

[0.3.0]: https://github.com/element54/slotpilot/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/element54/slotpilot/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/element54/slotpilot/releases/tag/v0.1.0

