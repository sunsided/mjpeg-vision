# Patent screening

Last review: 2026-12-12. This is an engineering screening, not legal advice and not a freedom-to-operate analysis. The licenses of this crate grant no rights to third-party patents.

## Status values

| Status | Meaning |
|---|---|
| Classical | Established method published before 2000. Preliminary screening required |
| Review required | More recent method. Targeted patent screening required before publication |
| Screened | Documented searches, relevant claims assessed, no blocking claims identified |
| On hold | Potentially applicable claims identified or unresolved |

No status means "patent-free". Nobody can guarantee that.

## Methods in this crate

| Method | Published | Status | Estimated exposure |
|---|---|---|---|
| Baseline JPEG decoding | 1992, ITU-T T.81 | Classical, preliminary screening below | Low |
| Change detection from DCT coefficients | filed 1999, US6577766B1 | Classical, preliminary screening below | Low |
| Change bound from quantization intervals (`change`) | follows from the definition of quantization | Screened | Low |
| Comparison with stored low frequencies without DC, replaced once a change is proven (`Detector`) | comparison: 2004, US20040086152A1; replacement on change: 1989, US4855825A | Screened | Low |
| New reference for all blocks once the quantization gets much finer (`Detector`) | adapting the reference coefficients of all blocks with new images: 2004, US20040086152A1; the trigger follows from the definition of quantization | Screened | Low |
| Exhaustive block matching | 1981, Jain and Jain | Classical, not screened separately | Low |
| Block matching only where coefficients changed (`motion`) | 1990, US4958226A, for changed pixels | Screened | Low |
| Description of a single block (`features`) | follows from the definition of the DCT | Not screened separately. It describes one frame and detects neither change nor motion | Low |

**Release rule:** nothing with the status "Review required" or "On hold" is published. That includes pushing a branch or a history that contains it.

The dates 1981 and 1992 and their authors are from memory and not verified.

### On hold: background model on DCT coefficients

A running mean and variance per coefficient, with the distance of a block from them as the score. It was removed before the first commit and is not part of this repository.

US9712828B2 is in force in the United States. Claim 1 covers a memory and a processor that select a block of compressed video, determine "without decompression" a statistic based on "one or more of" a sum of coefficient magnitudes, a sum of motion vector magnitudes, a background mean and a background covariance, and compare it to a threshold to find foreground motion. One of the four inputs may be enough. The claim names no application and no video format. Independent claims 9 and 15 also require motion vectors, which Motion JPEG does not have.

There is strong prior art from before the priority date, 2015-05-27:

- **US7418134B2**, Princeton University, published as an application in 2005. It mentions DCT coefficients that are "readily available or easily extractable" from Motion JPEG. Per block, it keeps a running mean and variance of the DC coefficient and of a weighted sum of coefficient magnitudes, and compares the difference to a threshold. It does not say outright that nothing is decompressed. Google Patents does not list it among the citations of US9712828B2.
- **Springett and Vendrig (Canon), "Spatio-activity based object detection"**, [arXiv:0803.1586](https://arxiv.org/abs/0803.1586), March 2008, called SAMMI. It reads Motion JPEG and states that it does not decompress to pixels, which US7418134B2 does not say outright. Per block, it keeps several stored states ("modes") of 8 DCT coefficients, compares a weighted sum of absolute coefficient differences to a threshold, and updates the modes with an approximated median. It does not use a mean or a covariance. The text of US9712828B2 on Google Patents mentions neither the paper nor its authors.
- **WO2003010727A1**, published in 2003: foreground and background from quantized or dequantized coefficients.
- Wang et al., "Modeling Background and Segmenting Moving Objects from Compressed Video", 2008. Only the abstract was read.
- Dey and Kundu, "Robust Background Subtraction for Network Surveillance in H.264 Streaming Video", 2013, by the inventors themselves. Not read.

This supports an argument that claim 1 is invalid. It does not clear the method: a granted patent is presumed valid, and the maintenance fees were paid in 2020 and 2024. Before the model returns, a patent attorney should review claim 1 against these documents, the examination file and the certificate of correction of 2017. The last two were not read.

SAMMI is prior art, not a way around the patent. Its score is close to the statistic of claim 1, and its record of age and hit count per mode leads to US8305440B2, see "Patents looked at".

The same caution applies to applications. Comparing a sum of coefficient magnitudes, such as the energies from `features`, to a threshold in order to find moving objects comes close to claim 1. Nothing in this repository does that.

### Why the others are considered screened

- **Change bound.** No claim was found that derives a change threshold from the width of quantization intervals. The comparison of coefficients itself is the subject of US6577766B1 and EP1416734B1, both listed as expired.
- **`Detector`.** US20040086152A1, published in 2004 and abandoned, describes the same comparison: stored low-frequency coefficients without DC, a difference per block, a threshold, and a count of changed blocks. US4855825A, granted in 1989, stores the new block as the reference when the change exceeds the threshold.
- **New reference after a finer quantization.** The last searches for this returned 115 titles, and claim 1 of the 16 closest was read, some of them in translation. No claim was found that replaces a reference because of the quantization step. US9521377B2 takes a new reference in fixed cycles and counts events over a longer observation cycle; `Detector` has neither. US10284880B2 claim 1 selects a new key frame when a frame compresses badly relative to the old one, but also needs conditioned coefficients of the frames in between, which are stored. `Detector` measures no compression and stores no altered coefficients.
- **US9712828B2 and these two.** They compute neither a sum of coefficient magnitudes of a block nor a mean or covariance of the background. They compare a block with one earlier block. This is an assessment of the wording, not a legal opinion, and claim 1 is broad.
- **Limited block matching.** US4958226A describes it as known in 1989: blocks without a significant change are repeated, and motion is estimated for the others.

## Candidate: background model on decoded pixels

Status: **Classical**, preliminary screening done. Not implemented. An experiment showed little use for it, see `docs/background-models/README.md`.

Each frame is decoded to luma pixels. The model keeps one value per pixel and moves it by a fixed step towards the new value. A pixel is foreground if it differs from the model by more than a fixed number of grey levels. Foreground pixels are counted per block.

Every part was published before 2000:

- **Update rule:** McFarlane and Schofield, "Segmentation and tracking of piglets in images", 1995, [doi:10.1007/BF01215814](https://doi.org/10.1007/BF01215814). The paper itself was not read. A [report by Cheung and Kamath](https://www.osti.gov/servlets/purl/859918) describes the step of one up or down and cites it for that, and so do Manzanera and Richefeu, 2004.
- **Difference to a calculated background with a threshold:** [US5034986A](https://patents.google.com/patent/US5034986A/en), Siemens, priority 1989, expired.
- **Foreground pixels counted per block with a threshold:** [US5915044A](https://patents.google.com/patent/US5915044A/en), Intel, priority 1995, expired.

The closest patents, as listed by Google Patents on 2026-12-12:

| Patent | Owner | Status | Relation |
|---|---|---|---|
| [US20120237125A1](https://patents.google.com/patent/US20120237125A1/en) | Intel | Abandoned. [TWI511083B](https://patents.google.com/patent/TWI511083B/en) of the same family has ceased | Claim 1 covers the update rule itself, 16 years after the paper |
| [US8094943B2](https://patents.google.com/patent/US8094943B2/en) | Motorola Solutions | Active, estimated expiry 2030-06-29 | **The closest one in force.** Claims 1, 12 and 21 compare each pixel with a background image and a threshold. They need a measure "defined in relation to a range of possible values" of the color characteristic; the description divides 255 by the difference. A plain difference in grey levels has no such relation, but the wording is broad |
| [US10303955B2](https://patents.google.com/patent/US10303955B2/en), US9349054B1, US10872243B2 | Intellective AI | Active, priority 2014 | Claims 1, 10 and 15 of the first need single pixels to be reclassified because of other pixels. The other two were not read |
| [US8009918B2](https://patents.google.com/patent/US8009918B2/en); [US10489916B2](https://patents.google.com/patent/US10489916B2/en) and EP3255585B1 | Université de Liège; Axis | Active. EP2015252B1 of the first family is listed as not in force | Claim 1 of each US patent needs a collection of samples per pixel |
| US8630442B2 | IBM | Active | Only the application [US20080226172A1](https://patents.google.com/patent/US20080226172A1/en) was read. Its claims need a map of accumulated motion that adjusts the background |
| US9154747B2, US10051246B2 | Pelco | Active | Only the application [EP2656313A1](https://patents.google.com/patent/EP2656313A1/en) was read. Its claims need a short-term and a long-term background |
| [US9292743B1](https://patents.google.com/patent/US9292743B1/en) | PureTech Systems | Active, estimated expiry 2034 | Claims 1, 7 and 17 need a histogram per pixel |

All three independent claims of US9712828B2 decide "without decompression". A decision on decoded pixels is outside of that wording.

The status holds only within these limits:

- The decision uses decoded pixels only. Coefficients do not preselect blocks.
- One value per pixel and a fixed step. No samples, histograms, modes, second background or map of past motion.
- The threshold is a fixed number of grey levels. It is not scaled by the value range and does not depend on the brightness of a pixel.
- No filter changes the class of a pixel because of its neighbors. The count per block is only reported.
- No tracking and no classification of objects.

## Excluded

| Method | Reason |
|---|---|
| Motion detection from the coded size of blocks | US10321132B2, see below. `Component::bits` is spatial information only. No function in this crate compares sizes between frames or derives change or motion from them |
| Event streams in the style of event cameras | Crowded field, not screened |
| Neural networks | Out of scope for this family of crates |

## Patents looked at

Data from Google Patents on 2026-12-12. Its status and expiry dates are estimates.

Claim 1 of each was read in the text of Google Patents, in translation where needed. All independent claims were read only for US9712828B2, US9648355B2, US10284880B2, US9521377B2, US8295541B2 and US8305440B2. Other independent claims may be broader.

| Patent | Owner | Status | Relation |
|---|---|---|---|
| [US9712828B2](https://patents.google.com/patent/US9712828B2/en) | Indian Statistical Institute | Active until 2035-07-23, maintenance fees recorded as paid. Family: United States and one international application. No national patents elsewhere listed | **Claim 1 comes very close to a background model on DCT coefficients**, see "On hold" |
| [US10321132B2](https://patents.google.com/patent/US10321132B2/en), [US9053366B2](https://patents.google.com/patent/US9053366B2/en), [EP2770740B1](https://patents.google.com/patent/EP2770740B1/en) | Honeywell | Active, estimated expiry 2033 to 2034. US9497479B2 and Chinese members not read | Claim 1 of each detects motion from macroblock *sizes*. Not implemented, see "Excluded" |
| [US10284880B2](https://patents.google.com/patent/US10284880B2/en), [US9648355B2](https://patents.google.com/patent/US9648355B2/en) | Eagle Eye Networks, now Brivo | Active, estimated expiry 2035 | Compression of JPEG sequences relative to key frames. No independent claim requires that an image is encoded again, so the fact that this crate writes none is not what separates it. US9648355B2 claim 1 needs a low-pass filter chosen to reach a target compression size. US10284880B2 claims 1, 2 and 12 need "conditioned" coefficients of the frames between key frames, which are stored. Claim 2 is the closest: differences to a key frame and a selection of blocks to condition. This crate alters no coefficients. `Detector` does take a new reference at times, see above. Relevant for an application that thins out recordings this way |
| [US11164328B2](https://patents.google.com/patent/US11164328B2/en) | Pintel | Active, estimated expiry 2039 | Claim 1 needs the data size of macroblocks and motion vectors |
| [US11257226B1](https://patents.google.com/patent/US11257226B1/en) | Amazon | Active, estimated expiry 2039 | Claim 1 needs downsampled pixels and a trained classifier |
| [US11887314B2](https://patents.google.com/patent/US11887314B2/en) | SmartThings | Active, estimated expiry 2041 | Claim 1 needs motion vectors and trained models |
| [KR103023675B1](https://patents.google.com/patent/KR103023675B1/en) | SK Telecom | Active, estimated expiry 2039 | Claim 1 needs motion vectors from the stream |
| [US10181088B2](https://patents.google.com/patent/US10181088B2/en) | Canon | Active, estimated expiry 2034 | Claim 1 needs several models per block, each in two parts with different update methods |
| [US8305440B2](https://patents.google.com/patent/US8305440B2/en) | Canon | Active, estimated expiry 2031-09-09 | Springett, co-author of SAMMI, is an inventor. Claims 1, 9 and 10 need several candidate mode models per visual element, and classify background by comparing a relation between the activity count and the age of the matching mode to a threshold. Not implemented: `Detector` keeps one reference per block, without count or age |
| [US9521377B2](https://patents.google.com/patent/US9521377B2/en) | Sercomm | Active, estimated expiry 2034 | Claims 1 and 10 need a reference updating cycle, a checking cycle and a longer observation cycle in which events are counted |
| [US8295541B2](https://patents.google.com/patent/US8295541B2/en) | Vision Fire and Security | Lapsed, fees not paid | Compares positions of edges with a reference image |
| [US7418134B2](https://patents.google.com/patent/US7418134B2/en) | Princeton University | Lapsed, fees not paid | Background model of a DC feature and a weighted sum of coefficients. Prior art for the background model |
| [US8837823B2](https://patents.google.com/patent/US8837823B2/en) | Canon | Lapsed, fees not paid | Two classes of blocks with stable and unstable texture |
| [US7421727B2](https://patents.google.com/patent/US7421727B2/en) | Canon | Lapsed, fees not paid | Motion detection settings between a camera server and a terminal |
| [US6577766B1](https://patents.google.com/patent/US6577766B1/en) | Logitech | Expired in 2019 | Classifies blocks as modified by comparing some of their DCT values |
| [US20040086152A1](https://patents.google.com/patent/US20040086152A1/en), [EP1416734B1](https://patents.google.com/patent/EP1416734B1/en) | Agilent | Abandoned; expired in 2023. JP2004153829A is listed as pending, but was filed in 2003 | Compares transform coefficients with stored reference coefficients |
| [EP1255226B1](https://patents.google.com/patent/EP1255226B1/en) | Compushack | Expired in 2021 | Compares sums of coefficients of two coded images |
| [US20060013495A1](https://patents.google.com/patent/US20060013495A1/en), [WO2003010727A1](https://patents.google.com/patent/WO2003010727A1/en) | Agency for Science, Technology and Research, Singapore | Abandoned; ceased | Changes and a learned background from quantized coefficients, Motion JPEG included. Prior art for `change` and the background model |
| [US4855825A](https://patents.google.com/patent/US4855825A/en), [US4958226A](https://patents.google.com/patent/US4958226A/en) | VISTA COMMUNICATION INSTRUMENTS Inc; AT&T | Expired in 2006 and 2009 | Prior art for the replacement rule of `Detector` and for the limited block matching |
| [US5809173A](https://patents.google.com/patent/US5809173A/en) | AMD | Expired, filed in 1995 | Claim 1 reuses the result of the inverse transform if the coefficients of a block differ from the previous frame by less than a threshold. Not implemented. Further prior art for comparing coefficients between frames |
| [US4698672A](https://patents.google.com/patent/US4698672A/en) | Compression Labs | Expired in 2006 | Run-length coding, once asserted against JPEG |

## Searches

Done on 2026-12-12:

- Google Patents, field search, granted patents with a priority after 2006-12-12. All titles were reviewed, and claim 1 of the closest hits was read.

| Query | Hits |
|---|---|
| `"motion detection"`, `"DCT coefficients"`, `JPEG`, `surveillance` | 20 |
| Claims: DCT or transform coefficients, motion or change, threshold, background or reference; classes G06T7/20, G06T7/254, G08B13/196 | 12 |
| `"DCT coefficients"` or `"quantized coefficients"`, background model, variance, compressed domain or Motion JPEG | 10 |
| Motion JPEG, motion or change detection, quantized coefficients or step, previous frame; classes as above and H04N7/18 | 1 |
| JPEG, DCT, low power or battery, motion detection; claims: coefficients, motion | 0 |
| Claims: quantization step, table, interval, error or noise, difference, changed or moving, block; G06T7 and G08B13/196 | 16 |
| Claims: quantization, reference or background, motion or change; G08B13/196 | 6 |
| Claims: as above, and update, replace or reset; G06T7/20 or G06T7/254 | 99 |
| Claims: compression ratio or rate, image quality or encoding parameter, reference or background image, update, replace or reset, motion or change detection or moving object; G08B13/196, G06T7/20 or H04N7/18 | 9 |
| Claims: "quantization table", reference, background or previous, motion, change or difference; JPEG, surveillance or monitoring, motion or change detection | 1 |
| Claims: motion vector, changed or moving blocks, search; DCT; G06T7/20, G06T7/223, H04N19/51 | 2 |

- 19 web searches on the same topics, 10 of them limited to Google Patents and one of these in Chinese.
- 5 web searches on replacing the reference when the quality or the quantization changes, 4 of them limited to Google Patents. The independent claims of the closest hits were read.
- 22 queries of the arXiv API on this and other methods of the crate family, and a few web searches for patents by the authors of the hits. They led to SAMMI and US8305440B2. This was not a systematic search by inventor or assignee, so further Canon patents on mode models may exist.
- For the background model on decoded pixels: 10 web searches for patents, 9 of them limited to Google Patents and one of these in Chinese, and 3 for the literature. The claims of about 40 hits were looked at, the independent claims of the closest ones in full unless noted. There was no field search on Google Patents with hit counts, so this is a preliminary screening and not "Screened".

Not done: Espacenet, DPMAregister, J-PlatPat and the USPTO search. Pending applications were not searched. Patents in languages without a machine translation are likely to be missed, as are patents that avoid the usual terms. The legal status comes from Google Patents and was not checked in the registers.
