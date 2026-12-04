# Edit the video by editing the words

In the **Text** panel your video becomes a document. Delete words and the video is cut there. It's the fastest way to clean up a talking video.

![Red marks show what will be cut](../images/text-cut-marks.png)

## First: write down the words

1. Click **Text** in the bottom bar.
2. Click **Write down the words**. Qassa listens to the video (the first time it downloads the listening model, about 550 MB). Captions come with it; you can hide them in Captions.

## Clean up in one click

Three buttons at the top of the panel:

| Button | What it removes |
|---|---|
| **Remove pauses** | Silences longer than 0.6 s are shortened to 0.3 s, so it still sounds natural |
| **Remove filler words** | "um", "uh", "آآ", "امم" and similar. Words that often carry meaning, like "يعني" or "like", are left alone |
| **Remove bad takes** | When you said a line more than once, Qassa keeps your last try. It catches false starts ("So today… So today we will…"), repeated sentences and stumbles ("the the") |

Each button shows how many it found and how much shorter the video will be. **Point at a button before you click: red marks on the timeline show what will be cut.**

After the cut, a note tells you what happened ("Removed 12 pauses. The video is 8 s shorter.") with **Undo**.

## Cut any words yourself

1. Click a word to jump the video there.
2. Click the first word, then **Shift + click** the last word to select a stretch.
3. Press **Delete** (or **Cut**). That part of the video is gone.

Pauses are shown in the text too ("Pause, 1.2 s"), so you can select and delete them like words.

## Story: change the order

The **Story** tab splits a longer talk into parts at pauses and sentence ends (simple rules, not AI). Click a part to go there, and use **Move earlier** / **Move later** to tell the story in another order. The picture and speech move together; music stays where it is.

## Good to know

- Every action is one undo step.
- Your original files are never changed. Cutting only changes which parts of them are used.
- Removing pauses and fillers uses simple rules, not AI. The listening (writing down the words) is AI.

> ⚠️ **Not yet verified:** the listening model sometimes leaves out filler words, so "Remove filler words" may find fewer than you hear. Real-world results are still being tested.
