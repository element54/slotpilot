# Certificate designs

This page shows the tab, the editor, how designs come and go, and how a design is chosen for printing. What a design may hold, so that you can write one by hand, is in [Certificate format](../reference/certificate-format.md).

In short: certificate designs of your own are managed under **Admin** → **Appearance & output** → **Extensions**, on the **Certificates** tab. Make one there in the editor, by dragging fields on the page, or upload one in a package on the **Installed** tab; export it to share it, and choose it when you print certificates, beside the five designs that come with SlotPilot.

## What a certificate design is

A certificate design is a part of an extension package (a package may hold several, and themes, layouts and plugins beside them): one A4 page, upright or across, with a paper colour, a background image, fonts and images of its own, and fields placed on it: texts such as the place, the name, the car and the values of the run, and pictures such as the logo or the driver's photo.

The five designs that come with SlotPilot (**Classic**, **Motorsport**, **Minimal**, **Retro** and **Kids**) are part of the program, not packages: they are always there and cannot be changed or deleted, so the list on this tab leaves them out. They are made of the same fields as a design of your own, with their ornaments as images; they are shown below the list, to copy as a design of your own (see [Copying a design that comes with SlotPilot](#copying-a-design-that-comes-with-slotpilot)).

## The Certificates tab

Open **Admin** → **Appearance & output** → **Extensions** and the **Certificates** tab (`/extensions/certificates`). Only administrators see the page.

![The Certificates tab of the Extensions page: the design chosen for printing named above the list; the list with a design across marked as chosen and a design with a problem; beside it the preview of the chosen design with a winner's certificate; below them the five designs that come with SlotPilot, each with its button to copy it.](../images/operations/extensions-certificates.png)

Above the list the tab names the design that certificates are printed with now: the one race control chose last when printing, which the print view offers first. It may be one of the five that come with SlotPilot.

The list shows every design of the packages in the data folder:

- **Name** and **Id**: the name from the design's `extension.json` and its id, `<package>/<design>` (a design "Club frame" made here in a new package is `club-frame/club-frame`);
- **Page**: **Upright** or **Across**;
- **Version**;
- **Used**: **Chosen** for the design certificates are printed with;
- **State**: for a design with a problem, what is wrong and in which file or value (the same texts as for any package; see [extension_invalid](../reference/errors.md#extension_invalid)). Such a design cannot be chosen or printed until you fix it;
- the buttons: edit the design (only one made here) and copy it (both not for a design with a problem). A design of a package you uploaded cannot be edited: copy it to change it. Export and delete its package on the [Installed](themes-and-extensions.md#the-installed-tab) tab.

**New design** above the list opens the editor on a new design (see [Making a design](#making-a-design)).

**Preview** beside the list shows one design as it is printed, made small, with sample data: the winner of a race with a driver's photo and a car's image as neutral pictures, and the logo a certificate would show (see [Designs](../race-control/records-statistics-certificates.md#designs)). Pick the design to show under **Design**; at first it is the chosen one. Designs with a problem cannot be shown.

**Designs to copy** below the list shows the designs that come with SlotPilot, each as it is printed with the same sample data, marked **Chosen** when certificates are printed with it, with **Copy as own design** (see below).

## Making a design

**New design** opens the editor on a starter layout: an upright page with the logo, the title "Certificate", the event, the place, the name, the drivers, the car, the values, the location and date, and the signature, each where it fits. A design of your own can be copied too (the copy button in its row, named "… (copy)") and changed (the edit button), and so can a design that comes with SlotPilot (below).

![The certificate design editor: on the left the page across with its frame, title, photos, place, name, values, logo, sponsor and signature, the name field selected with its handles; below it the sample data; on the right the name, the tabs Fields, Page and Fonts, the list of fields and the form of the name field.](../images/operations/certificate-editor.png)

On the left is the page as it prints, with sample data; on the right the form: the design's **Name** and three tabs, **Fields**, **Page** and **Fonts**. Nothing is kept until you click **Save**; leaving with changes not saved asks first.

### Copying a design that comes with SlotPilot

**Copy as own design** under **Designs to copy** makes a design of your own that looks exactly like the one that comes with SlotPilot, with its fields and its images (such as Classic's frame, rule, laurel and seal, or the drawings behind Motorsport, Retro and Kids). The copy is named after it in the language of the page, e.g. "Classic (copy)"; in a new package its id is then `classic-copy/classic-copy`.

It first asks which package the copy goes into (see [Packages made here](themes-and-extensions.md#packages-made-here)). The editor opens on it at once: change it there, and choose it when you print certificates. The design that comes with SlotPilot stays as it is.

### Fields on the page

Each field has a dashed frame on the page. Click a field to select it: its frame turns solid and gets eight handles.

- **Drag** a field to move it, or a handle to change its size. Fields snap to a 1 mm grid; hold **Alt** while dragging to place them freely, to a tenth of a mm. A field always stays on the page and at least 1 mm wide and high.
- With the keyboard, **Tab** goes from field to field, the arrow keys move the selected field by 1 mm (by 10 mm with **Shift**), **Delete** removes it and **Esc** lets go of it (and puts a field back while it is being dragged).
- A large field on top can hide smaller ones below it on the page. Select those in the list of fields, or reach them with Tab.
- Some systems use dragging with **Alt** to move windows. Type the exact values in the field's form instead.

### The list of fields and their form

The **Fields** tab lists the fields in the order they are drawn: a field further down lies on top of the ones above it. Each row selects its field and has buttons to move it up or down and to remove it. Below the list, choose a **Kind of field** and click **Add field**; it appears in the middle of the page. For an image, **Add image** asks for the picture first. A design has at most 60 fields.

The form below shows the field selected:

- **Kind**: what the field shows (a free text, the place, the name, the drivers of a team, the car, the run, the event, the location, the date, the signature, the values of the run; a picture: the logo, the driver's photo, the car's image or an image of the design; or a line or a box of one colour). Changing the kind keeps the field's place and the look of its text.
- **Place and size** in mm from the page's top left corner, and how far it is **Turned** about its middle. A field that follows another (see below) has **Below the field before** instead of its distance from the top.
- For a text:
  - the text of a free text field; line breaks are kept;
  - the **Font** with its **Weight** (400 regular, 700 bold) and **Style**, the **Colour** and **Capitals**;
  - the **Size**, the **Smallest size** and the **Size when wrapped** in pt. A text too long for its field gets smaller down to the smallest size, then wraps; what still does not fit runs out of the field and is never cut off;
  - the **Alignment** across and **Down the field**, the **Line height** and the **Letter spacing** (in em, a share of the size; **Balance the spacing when centred** keeps a centred spaced text in the middle);
  - a **Shadow** and a **Box behind the text** that grows with it: its fill, border, round corners, slant and the room around the text;
  - for the place, **Smaller with more digits**; for the signature, the caption under its line and the line's colour and thickness.
- For the values, also their **Layout** (side by side, one below the other, or as a table with the label left and the value right); the size, colour, letter spacing and capitals of their labels and the room between value and label; lines above, below and between them; the labels above the values; the room between the values; the size of their icons and a **Box round each value**.
- For a picture: **How the image fills the field**: whole, with margins where its shape differs, or filling the field with the edges cut off, and where it sits in the field. An image of the design also has its file. A **Frame** cuts the picture to its shape (round corners, slanted) with a border over it, or puts it on a card with room around it.
- For a line or a box: its colour, a line's thickness, and a box's border, round corners and slant.

What a value of the values block has of its own (another colour, a wider tile, an icon, as the Kids design has) is set only in the manifest ([The values](../reference/certificate-format.md#the-values)); a copy keeps it.

A free text and the caption of a signature may hold placeholders in braces that fill in the certificate: `{name}`, `{drivers}`, `{car}`, `{location_date}` and the others, and `{t:title}` and other words in the language of the certificate. A line whose placeholders are all empty is left out. The list is in [Placeholders](../reference/placeholders.md#on-certificates).

Some fields can be empty on a certificate, such as the drivers for a single driver or a missing photo. A field keeps its place anyway, unless it follows another: a field written with `follows` in the design starts below the field it follows and moves up when that one shows nothing, so a column of lines closes up ([Fields that follow others](../reference/certificate-format.md#fields-that-follow-others)). The editor keeps such a field following when you move it; set it up by writing the design by hand, or start from a copy.

### Page, paper, background and logo

The **Page** tab has:

- **Upright or across**. Fields that would no longer fit are pulled back onto the page.
- **Paper colour**, under the background image; white by default.
- **Background image**, which covers the whole page.
- **Logo of the design**: the **Logo** field shows it instead of the logo for printouts, the track logo, the theme's or the SlotPilot logo (see [Designs](../race-control/records-statistics-certificates.md#designs)).

### Fonts and licences

The texts can use the fonts that come with SlotPilot (Inter, Noto Serif Display, Tangerine, Roboto, Roboto Condensed, Fraunces, Jost, JetBrains Mono) and the generic families.

For a font of your own, click **Font from a file** in a text field's form, or **Add font file** on the **Fonts** tab. The font is named after its file (WOFF2, WOFF, TTF or OTF, at most 5 MiB each) and can then be chosen for every text. On the **Fonts** tab each file can say which **Weights** it covers (one, as `400`, or a range, as `100 900`) and its **Style**, and further files can be added to a font, say its bold. A design has at most 8 fonts of its own.

The font files travel with the design when it is exported. Use only fonts whose licence lets you print with them and pass them on, such as fonts under the SIL Open Font License; a font installed on your computer may not allow that.

### Sample data and warnings

Below the page, **Sample data** chooses what the page shows: the certificate of a race, of a series or of a race evening, for a single driver or a team (**A team**), and with **A long name**, to see how a long name gets smaller and wraps. The values are those a certificate of that kind lists; the driver's photo and the car's image are grey placeholders.

Below the page the editor warns of:

- a text that runs out of its field with the sample data; the field is also marked red on the page and in the list. Make the field larger or its smallest size smaller.
- a text with little contrast to the paper colour, while the design has no background image.

The warnings do not keep you from saving.

### Saving

**Save** checks the design first: a value out of range, a colour that is no colour or an empty name is marked at its field, and the tab and field with the first problem open. Then the design is made (for a new design or a copy, in the package you choose; see [Packages made here](themes-and-extensions.md#packages-made-here)), its new images and fonts are uploaded, and the design is saved. If SlotPilot still refuses something, the reason shows at the field it concerns, and above the page.

### Tips for images

- A background covers the whole A4 page. An SVG drawing stays sharp at any size and is small; it is cleaned of anything but drawing when uploaded. For a photo, a JPEG or WebP of about 3508 × 2480 pixels (A4 across at 300 dpi; 2480 × 3508 upright) is plenty. Images may be at most 10 MiB.
- Keep images no larger than needed: a large background makes printing slow on some printers.
- For logos and sponsors, an SVG or a PNG with a transparent background fits any paper colour.
- Leave the edge of the page free of important content; many printers cannot print right to the edge.

## Importing and exporting

A certificate design travels as a ZIP file of its folder, with its images and fonts.

- **Upload package …** on the **Installed** tab of the **Extensions** page takes such a ZIP file, for every kind of package. If a package with the same id is there already, the page asks before it replaces it. If SlotPilot refuses the package, the page says why, with the file and value where it found the problem.
- **Export** in the package's row on the **Installed** tab gives that ZIP file, also of a package with a problem, so you can fix it and upload it again.

Before you share a design, make sure you may pass on its fonts and images: fonts in particular come with licences, and the licence of an uploaded font is not checked.

A design can also be copied into the data folder by hand, as a theme can (see [Adding a theme by hand](themes-and-extensions.md#adding-a-theme-by-hand)): its folder goes into `extensions`, named as its id. Reload the **Extensions** page to see it.

A design may not take the name of a design that comes with SlotPilot (`classic`, `motorsport`, `minimal`, `retro`, `kids`) as its id, so that the design chosen is never in doubt.

## Deleting a design

Delete the design's package on the [Installed](themes-and-extensions.md#the-installed-tab) tab, or remove only the design from a package made here (**Remove** in the package's details); both ask first. If it is the design certificates are printed with, the question says so: afterwards the print view offers **Classic** first until race control chooses another design.

## Choosing a design for printing

The design is chosen where certificates are printed: on the certificates of a result, a series or a race evening (see [Printing certificates](../race-control/records-statistics-certificates.md#printing-certificates)). Your own designs without a problem are offered there after the five that come with SlotPilot, sorted by name, each with a small preview, upright or on its side; SlotPilot remembers the design chosen last.

If the chosen design is deleted or gets a problem, certificates are offered in **Classic** until it is back and works.

The designs are in the `extensions` folder and so in every [backup](backup-and-restore.md); the design chosen is kept in the database.
