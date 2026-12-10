# `cnv-bichat-rs`

CNV detection from amplicon depth

## Parameters

These are the global parameters, shared between the `new-ref` and the `cnv-run` subcommands.

- [`--workdir <WORKDIR>`](#cnv-bichat-rs-workdir): Working directory
- [`--design-bed <DESIGN_BED>`](#cnv-bichat-rs-design-bed): Panel design BED file (columns: contig_id, GENE, region_id)

<a id="cnv-bichat-rs-workdir"></a>
### `--workdir <WORKDIR>`

Working directory

| Field      | Value                 |
| ---------- | --------------------- |
| Usage      | `--workdir <WORKDIR>` |
| Required   | Yes                   |
| Value      | Yes                   |
| Value name | `WORKDIR`             |

<a id="cnv-bichat-rs-design-bed"></a>
### `--design-bed <DESIGN_BED>`

Panel design BED file (columns: contig_id, GENE, region_id)

| Field      | Value                       |
| ---------- | --------------------------- |
| Usage      | `--design-bed <DESIGN_BED>` |
| Required   | Yes                         |
| Value      | Yes                         |
| Value name | `DESIGN_BED`                |

## Subcommands

<a id="cnv-bichat-rs-new-ref"></a>
- [`new-ref`](#cnv-bichat-rs-new-ref): Generates new reference BED file
<a id="cnv-bichat-rs-cnv-run"></a>
- [`cnv-run`](#cnv-bichat-rs-cnv-run): Evaluate CNV for samples found in <INPUT_FILES>

## `cnv-bichat-rs new-ref`

Generates new reference BED file

This command takes either a zip archive or a BED/TSV coverage file, and assumes that reported depths are baseline data. The resulting baseline will only contain the regions specified in the design bed file (see )

### Parameters

- [`<input_file>`](#cnv-bichat-rs-new-ref-input-file): Genexus .zip archive or coverage file (.bed / .tsv)
- [`--output-file <OUTPUT_FILE>`](#cnv-bichat-rs-new-ref-output-file): .bed reference file to create in workdir

<a id="cnv-bichat-rs-new-ref-input-file"></a>
#### `<input_file>`

Genexus .zip archive or coverage file (.bed / .tsv)

| Field      | Value          |
| ---------- | -------------- |
| Usage      | `<input_file>` |
| Required   | Yes            |
| Value      | Yes            |
| Value name | `INPUT_FILE`   |

<a id="cnv-bichat-rs-new-ref-output-file"></a>
#### `--output-file <OUTPUT_FILE>`

.bed reference file to create in workdir

| Field         | Value                         |
| ------------- | ----------------------------- |
| Usage         | `--output-file <OUTPUT_FILE>` |
| Required      | No                            |
| Value         | Yes                           |
| Value name    | `OUTPUT_FILE`                 |
| Default value | `reference.bed`               |

## `cnv-bichat-rs cnv-run`

Evaluate CNV for samples found in <INPUT_FILES>

This subcommand will generate, inside the workdir folder: - amplicon_ratio.xlsx (one column per sample, one line for each amplicon's estimated duplication level) - gene_ratio.xlsx (one column per sample, one line for each gene's estimated duplication level) - cnv_amplicon_report.html (tabbed html, one tab per sample, shows both a list of deletions, duplications, along with a plot of all observed ratios) - cnv_genes_report.html (tabbed html, one tab per sample, shows both a list of deletions, duplications, along with a plot of all observed ratios)

### Parameters

- [`<input_files>`](#cnv-bichat-rs-cnv-run-input-files): Genexus .zip archive(s) or list of coverage files (.bed / .tsv)
- [`--duplication-threshold <DUPLICATION_THRESHOLD>`](#cnv-bichat-rs-cnv-run-duplication-threshold): Ratio above which a ratio is classified as duplication
- [`--deletion-threshold <DELETION_THRESHOLD>`](#cnv-bichat-rs-cnv-run-deletion-threshold): Ratio below which a ratio is classified as deletion
- [`--reference-coverage-bed <REFERENCE_COVERAGE_BED>`](#cnv-bichat-rs-cnv-run-reference-coverage-bed): Reference BED coverage file (control sample without CNV)

<a id="cnv-bichat-rs-cnv-run-input-files"></a>
#### `<input_files>`

Genexus .zip archive(s) or list of coverage files (.bed / .tsv)

| Field      | Value           |
| ---------- | --------------- |
| Usage      | `<input_files>` |
| Required   | Yes             |
| Value      | Yes             |
| Value name | `INPUT_FILES`   |
| Multiple   | Yes             |

<a id="cnv-bichat-rs-cnv-run-duplication-threshold"></a>
#### `--duplication-threshold <DUPLICATION_THRESHOLD>`

Ratio above which a ratio is classified as duplication

| Field         | Value                                             |
| ------------- | ------------------------------------------------- |
| Usage         | `--duplication-threshold <DUPLICATION_THRESHOLD>` |
| Required      | No                                                |
| Value         | Yes                                               |
| Value name    | `DUPLICATION_THRESHOLD`                           |
| Default value | `1.76`                                            |

<a id="cnv-bichat-rs-cnv-run-deletion-threshold"></a>
#### `--deletion-threshold <DELETION_THRESHOLD>`

Ratio below which a ratio is classified as deletion

| Field         | Value                                       |
| ------------- | ------------------------------------------- |
| Usage         | `--deletion-threshold <DELETION_THRESHOLD>` |
| Required      | No                                          |
| Value         | Yes                                         |
| Value name    | `DELETION_THRESHOLD`                        |
| Default value | `0.5`                                       |

<a id="cnv-bichat-rs-cnv-run-reference-coverage-bed"></a>
#### `--reference-coverage-bed <REFERENCE_COVERAGE_BED>`

Reference BED coverage file (control sample without CNV)

| Field      | Value                                               |
| ---------- | --------------------------------------------------- |
| Usage      | `--reference-coverage-bed <REFERENCE_COVERAGE_BED>` |
| Required   | Yes                                                 |
| Value      | Yes                                                 |
| Value name | `REFERENCE_COVERAGE_BED`                            |
