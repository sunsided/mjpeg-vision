# Background models: what was considered and why there is none

As of 2026-12-12. This is a record of a decision, not a plan. `PATENTS.md` in the root of the repository has the patents, the search log and the limits. Nothing here is legal advice.

## Question

`Detector` reports waving leaves, because they are changes. A model of what is normal for each block would ignore them. The first one, a mean and a variance per DCT coefficient, is on hold because of US9712828B2. Is there another way?

## Decision

No background model for now. The only candidate that passed a preliminary patent screening does not solve the problem. The advice in the main README stays: skip the blocks of such regions.

## Options

| Option | Patents | Use | Verdict |
|---|---|---|---|
| Mean and variance per DCT coefficient | On hold, US9712828B2 | Learns how much each block varies, so it fits the problem | Wait for the review by an attorney |
| SAMMI, [arXiv:0803.1586](https://arxiv.org/abs/0803.1586), 2008 | Score close to US9712828B2, age and hit count close to US8305440B2 | Several states per block, made for Motion JPEG | Prior art for the review, not an implementation |
| Lower and upper quantile per DCT coefficient, count of coefficients outside | Not screened. Avoids only the wording of US9712828B2, and may count as equivalent | Learns a range per coefficient. Not tested | Not before the review |
| Approximated median per decoded pixel, 1995 | Classical, preliminary screening done | Finds objects that stopped, not a cure for leaves. See below | Not implemented |
| E-detectors, [arXiv:2203.03532](https://arxiv.org/abs/2203.03532), and rank martingales, [arXiv:2609.00536](https://arxiv.org/abs/2609.00536) | Not screened | Change detection with a bound on false alarms. Only the abstracts were read | Open |

The quantiles are an own combination, not a published method. They could follow [Frugal Streaming](https://arxiv.org/abs/1407.1121), which needs random numbers for every quantile except the median. Fixed steps of different size up and down would avoid that.

A recent paper is no sign that a method is free of patents. Authors often file first, applications stay secret for about 18 months, and an older and broader claim can cover a new method. SAMMI is an example: one of its authors is an inventor of US8305440B2. Methods published long ago are the better place to look.

## Experiment

`experiment.py` draws a scene of 320×240 pixels and 1000 frames, with sensor noise, waving leaves, a visitor who stops and leaves, and a sudden change of the light. It encodes the frames as JPEG at quality 75 and compares `Detector` with the approximated median. The numbers are the share of blocks flagged in the region in question.

| Situation | `Detector` | Median, 1 step per frame | Median, 1 step per 8 frames |
|---|---|---|---|
| static scene with noise | 0.0 % | 0.0 % | 0.0 % |
| waving leaves | 57.7 % | 47.2 % | 52.3 % |
| visitor just stopped | 0.3 % | 98.2 % | 100.0 % |
| standing for 30 to 40 frames | 0.2 % | 60.4 % | 100.0 % |
| standing for 90 to 100 frames | 0.0 % | 0.0 % | 99.8 % |
| standing for 320 to 340 frames | 0.0 % | 0.0 % | 59.5 % |
| empty spot, 10 to 20 frames after leaving it | 0.0 % | 97.3 % | 100.0 % |
| empty spot, 165 to 185 frames after leaving it | 0.0 % | 0.0 % | 92.8 % |
| light 20 levels brighter | 0.0 % | 11.1 % | 28.0 % |
| same light, 100 frames later | 0.0 % | 0.0 % | 0.0 % |

Leaves, the empty spot and the light should be 0 %. For the visitor who stands still, it depends on the question.

- **Leaves:** almost no gain. A fixed threshold does not know how much a pixel normally varies.
- **Standing objects:** the median sees them, `Detector` does not. A slower step keeps them longer, and leaves a longer ghost once they are gone.
- **Light:** the median reacts to it. `Detector` ignores the mean brightness of a block.
- **Memory:** 64 bytes per block instead of 10. That is 77 kB instead of 12 kB at 320×240, plus the decoding to pixels, which is too much for a microcontroller with 16 kB.

The scene is synthetic, and the thresholds were chosen once and not tuned. The numbers show a direction and are no benchmark.

To repeat it, with NumPy, Pillow and Cargo:

```sh
python3 docs/background-models/experiment.py
```

## When to look at this again

- **An attorney has reviewed claim 1 of US9712828B2.** Then the model with mean and variance can return, or the quantiles can be screened.
- **Someone needs to know whether an object stands where none was before,** such as a parcel or a parked car. The median would suit that as a separate feature next to `Detector`. Screen it again first: the detection of stopped and abandoned objects has its own patents in force, such as US9154747B2 of Pelco.
