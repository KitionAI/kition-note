---
description: Embedding notes, images, audio, video and PDF files in a note.
cssclasses:
  - soft-embed
---

An embed shows another file inside the note. It is a link with an exclamation mark in front.

## Embed a note

![[Gardening]]

Embed one section of a note with its heading, or one block with its id:

![[Gardening#Soil]]

![[Gardening#^watering-rule]]

## Embed an image

![[sunflower.png]]

Give a width, or a width and a height, after a pipe:

![[sunflower.png|250]]

![[sunflower.png|250x180]]

An image with alt text and a size: ![[sunflower.png|A sunflower in August|300]]

An image from the web, with Markdown syntax and a width:

![Sunflower|200](https://example.org/images/sunflower.jpg)

An inline icon sits in the text: open the menu ![[icon-menu.svg#icon]] and choose **Settings**.

## Embed audio, video and PDF

![[birdsong.mp3]]

![[timelapse.mp4]]

![[seed-catalogue.pdf]]

Open a PDF at a page, or set its height:

![[seed-catalogue.pdf#page=3]]

![[seed-catalogue.pdf#height=400]]

## Embed search results

A `query` block shows the result of a search:

```query
tag:#garden path:Projects
```

## Embeds in lists and quotes

- ![[seedlings.jpg|120]] Seedlings in March
- ![[seedlings-may.jpg|120]] The same tray in May

> ![[quote-card.png]]
> An embed inside a quote.

| Photo | Caption |
|---|---|
| ![[bed-one.jpg\|100]] | The first bed |
| ![[bed-two.jpg\|100]] | The second bed |

## Files that are not there

An embed of a file that does not exist is kept as written: ![[missing-file.png]]. The editor shows a placeholder in its place.

Embeds keep the note short: a long table or a list of steps can live in one note and appear wherever it is needed.
