---
description: Callouts set a block of text apart with a type, a title and an icon.
aliases:
  - Admonitions
---

A callout is a quote whose first line names a type between `[!` and `]`.

> [!note]
> A plain note callout. Its title is the name of its type.

> [!tip] A title of your own
> The text after the type is the title.

> [!warning] Titles can hold **bold**, `code` and [[04-callouts|links]]

> [!info]- A folded callout
> A minus sign after the type makes the callout start folded.

> [!question]+ An open callout that can fold
> A plus sign makes it start open, with a control to fold it.

## Content inside a callout

> [!example] Lists, code and tables
> - A list in a callout
>   - with a nested item
> 1. And a numbered one
>
> ```sh
> echo "code inside a callout"
> ```
>
> | Key | Value |
> |---|---|
> | colour | blue |
>
> $$a^2 + b^2 = c^2$$
>
> ![[photo.jpg|200]]

## Nested callouts

> [!question] Can callouts be nested?
> > [!todo] Yes, they can.
> > > [!example] Three levels deep.
> > > Still a callout.

## Types

These types each have their own colour and icon; some have other names that mean the same.

> [!abstract] Abstract, also `summary` and `tldr`

> [!todo] To do

> [!success] Success, also `check` and `done`

> [!failure] Failure, also `fail` and `missing`

> [!danger] Danger, also `error`

> [!bug] Bug

> [!quote] Quote, also `cite`
> Words worth keeping.

> [!custom-type] A type the editor does not know
> It is shown like a note callout.

>[!NOTE]
>Type names are not case sensitive, and the space after the marker is optional.

> [!tip]
A line without the marker continues the callout as a lazy line.

A quote that is not a callout:

> [not a callout] because there is no exclamation mark.

Callouts can be used to set apart warnings, summaries and examples without breaking the reading flow of the note.
