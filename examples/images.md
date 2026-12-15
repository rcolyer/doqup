# Pictures in Markdown

Images sit in the flow of the text and scale down to fit the window. Paths are
relative to the document, so a folder of notes and its pictures can move
together.

![How a Markdown file becomes the page you are reading](images/pipeline.svg)

With Pandoc syntax on, an image alone in its paragraph becomes a **figure**,
and its alt text becomes the caption, as above. Attributes set its size:

```markdown
![doqup's mascot, holding up a fresh page](../assets/icons/doqup.svg){width=130}
```

![doqup's mascot, holding up a fresh page](../assets/icons/doqup.svg){width=130}

## Images inside tables

Small images also work inline, in a table or mid-sentence like
this ![](../assets/icons/doqup-16.png) one.

| Icon | Size | Used for |
|:----:|-----:|:---------|
| ![](../assets/icons/doqup-48.png) | 48 px | Taskbar and window switcher |
| ![](../assets/icons/doqup-32.png) | 32 px | Title bar |
| ![](../assets/icons/doqup-16.png) | 16 px | Small lists and menus |

> [!TIP]
> When printing or exporting to PDF, doqup keeps each image whole on one page,
> and never lets it run into the margin.
