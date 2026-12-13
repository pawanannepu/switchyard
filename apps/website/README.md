# The switchyard website

A static site: a start page, a download page and the docs. The docs are the Markdown in [`docs/guide/`](../../docs/guide/), so there's one copy of every sentence.

```bash
pnpm website:dev      # http://localhost:4321, rebuilt as you edit
pnpm website:build    # into apps/website/dist
```

| File | What it does |
|---|---|
| `site.mjs` | The site's address, and the docs pages in sidebar order |
| `build.mjs` | Builds everything, and fails on a broken link, anchor or image |
| `pages/` | The start page, the download page and the 404 page |
| `public/` | The stylesheet, the script, fonts and pictures, copied as they are |
| `art/engrave.py` | Turns a photograph into a one-ink engraving |

[`website.yml`](../../.github/workflows/website.yml) deploys it to GitHub Pages. For another address, set `SITE_URL` when you build.

## Design

- One ink: red `#e5161f` on white paper, with `#220507` for text. Don't add a second color.
- Archivo, wide (`font-stretch: 125%`) for headings and normal for text. Spline Sans Mono for code. Both are under the SIL Open Font License; the license files are in `public/fonts/`.
- App pictures are real screenshots of real agents, not mockups.

## Pictures

The engravings are made from photographs that Jack Delano took for the US Office of War Information in Chicago's rail yards, in 1942 and 1943. They're in the public domain, from the Library of Congress through [Wikimedia Commons](https://commons.wikimedia.org):

| Picture | Photograph (file name on Wikimedia Commons) |
|---|---|
| `hero` | C and N RR Chicago.jpg |
| `tracks` | View of a classification yard at C & NW RR 1a34631v.jpg |
| `switchman` | Switchman throwing a switch at Chicago and Northwest Railway Company's Proviso yard. Chicago, Illinois, April 1943.jpg |
| `roundhouse` | Locomotives-Roundhouse2.jpg |
| `tower` | General view of the hump, Chicago and Northwestern (i.e. North Western) railroad classification yard, Chicago, Ill. LCCN2017878014.tif |
| `twilight` | View in a departure yard at Chicago and Northwestern Railway Company's Proviso yard at twilight. Chicago, Illinois, December 1942.jpg |

To make another one, install Pillow and NumPy, and run `python art/engrave.py photo.jpg public/images/name.webp --width 2000`. For white lines on a red page, add `--invert --ink '#ffffff' --paper '#e5161f'`.
