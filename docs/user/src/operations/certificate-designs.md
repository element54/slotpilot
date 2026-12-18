# Certificate designs

In short: certificate designs of your own are managed under **Admin** → **Extensions**, on the **Certificates** tab. Upload one as a ZIP file there, export it to share it, and choose it when you print certificates, beside the five designs that come with SlotPilot.

This page shows the tab, how designs come and go, and how a design is chosen for printing. What a design may hold, so that you can write one by hand, is in [Certificate format](../reference/certificate-format.md).

## What a certificate design is

A certificate design is an extension package of the kind `certificate`: one A4 page, upright or across, with a paper colour, a background image, fonts and images of its own, and fields placed on it: texts such as the place, the name, the car and the values of the run, and pictures such as the logo or the driver's photo.

The five designs that come with SlotPilot (**Classic**, **Motorsport**, **Minimal**, **Retro** and **Kids**) are part of the program, not packages: they are always there and are not listed on this tab.

## The Certificates tab

Open **Admin** → **Extensions** and click the tab **Certificates** (`/extensions/certificates`). Only administrators see the page.

![The Certificates tab of the Extensions page: the design chosen for printing named above the list; the list with a design across marked as chosen and a design with a problem; beside it the preview of the chosen design with a winner's certificate.](../images/operations/extensions-certificates.png)

Above the list the tab names the design that certificates are printed with now: the one race control chose last when printing, which the print view offers first. It may be one of the five that come with SlotPilot.

The list shows every design of your own:

- **Name** and **Id**: the name from the design's `extension.json` and the name of its folder;
- **Page**: **Upright** or **Across**;
- **Version**;
- **Used**: **Chosen** for the design certificates are printed with;
- **State**: for a design with a problem, what is wrong and in which file or value (the same texts as for any package; see [extension_invalid](../reference/errors.md#extension_invalid)). Such a design cannot be chosen or printed until you fix it;
- the buttons: export the design and delete it.

**Preview** beside the list shows one design as it is printed, made small, with sample data: the winner of a race with a driver's photo and a car's image as neutral pictures, and the logo a certificate would show (see [Designs](../race-control/records-statistics-certificates.md#designs)). Pick the design to show under **Design**; at first it is the chosen one. Designs with a problem cannot be shown.

## Importing and exporting

A certificate design travels as a ZIP file of its folder, with its images and fonts.

- **Upload package …** at the top of the **Extensions** page takes such a ZIP file, for every kind of package. If a package with the same id is there already, the page asks before it replaces it. If SlotPilot refuses the package, the page says why, with the file and value where it found the problem.
- **Export** in a design's row gives that ZIP file, also of a design with a problem, so you can fix it and upload it again.

Before you share a design, make sure you may pass on its fonts and images: fonts in particular come with licences, and the licence of an uploaded font is not checked.

A design can also be copied into the data folder by hand, as a theme can (see [Adding a theme by hand](themes-and-extensions.md#adding-a-theme-by-hand)): its folder goes into `extensions`, named as its id. Reload the **Extensions** page to see it.

A design may not take the name of a design that comes with SlotPilot (`classic`, `motorsport`, `minimal`, `retro`, `kids`) as its id, so that the design chosen is never in doubt.

## Deleting a design

The delete button in a design's row asks first. If it is the design certificates are printed with, the question says so: afterwards the print view offers **Classic** first until race control chooses another design.

## Choosing a design for printing

The design is chosen where certificates are printed: on the certificates of a result, a series or a race evening (see [Printing certificates](../race-control/records-statistics-certificates.md#printing-certificates)). Your own designs without a problem are offered there after the five that come with SlotPilot, sorted by name, each with a small preview, upright or on its side; SlotPilot remembers the design chosen last.

If the chosen design is deleted or gets a problem, certificates are offered in **Classic** until it is back and works.

The designs are in the `extensions` folder and so in every [backup](backup-and-restore.md); the design chosen is kept in the database.
