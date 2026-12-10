use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use clap::CommandFactory as _;
use clap::{Parser, Subcommand};
use clap_markdown_generator::generate_markdown_for_command;
use duckdb::{Connection, types::ValueRef};
use image::{ImageFormat, RgbImage};
use minijinja::Environment;
use plotters::prelude::*;
use plotters::style::Color;
use rust_xlsxwriter::{Color as XLColor, Format, Workbook};
use serde::Serialize;
use zip::ZipArchive;

/// Generates new reference BED file
///
/// This command takes either a zip archive or a BED/TSV coverage file, and assumes that reported depths are baseline data.
/// The resulting baseline will only contain the regions specified in the design bed file (see )
#[derive(Debug, Parser)]
pub struct NewRef {
    /// Genexus .zip archive or coverage file (.bed / .tsv)
    #[arg(required = true)]
    input_file: PathBuf,

    /// .bed reference file to create in workdir (relative to workdir)
    #[arg(long, default_value = "reference.bed")]
    output_file: PathBuf,
}

/// Evaluate CNV for samples found in <INPUT_FILES>
///
/// This subcommand will generate, inside the workdir folder:
/// - amplicon_ratio.xlsx (one column per sample, one line for each amplicon's estimated duplication level)
/// - gene_ratio.xlsx (one column per sample, one line for each gene's estimated duplication level)
/// - cnv_amplicon_report.html (tabbed html, one tab per sample, shows both a list of deletions, duplications, along with a plot of all observed ratios)
/// - cnv_genes_report.html (tabbed html, one tab per sample, shows both a list of deletions, duplications, along with a plot of all observed ratios)
#[derive(Debug, Parser)]
pub struct CNVRun {
    /// Genexus .zip archive(s) or list of coverage files (.bed / .tsv)
    #[arg(required = true, num_args = 1..)]
    input_files: Vec<PathBuf>,

    /// Ratio above which a ratio is classified as duplication
    #[arg(long, default_value_t = 1.76)]
    duplication_threshold: f64,

    /// Ratio below which a ratio is classified as deletion
    #[arg(long, default_value_t = 0.5)]
    deletion_threshold: f64,

    /// Reference BED coverage file (control sample without CNV)
    #[arg(long, required = true)]
    reference_coverage_bed: PathBuf,
}

impl NewRef {
    pub fn run(self, args: GlobalArgs, conn: &Connection) -> Result<()> {
        if !args.design_bed.exists() {
            bail!("Design BED not found: {:?}", args.design_bed);
        }
        if !self.input_file.exists() {
            bail!("Input file not found: {:?}", self.input_file);
        }

        let output_path = args.workdir.join(&self.output_file);
        if output_path.exists() {
            bail!("Reference file already exists: {:?}", output_path);
        }
        if !output_path.starts_with(&args.workdir) {
            bail!("Output reference file must be in `workdir` or one of its subdirectories.")
        }

        let bed_files: Vec<PathBuf> =
            if self.input_file.extension().and_then(|s| s.to_str()) == Some("zip") {
                let extracted_dir = args.workdir.join("extracted");
                let beds = extract_amplicon_files_from_zip(&self.input_file, &extracted_dir)?;
                if beds.is_empty() {
                    bail!(
                        "No <sample>/*.amplicon.cov.xls files found in archive: {:?}",
                        self.input_file
                    );
                }
                beds
            } else {
                vec![self.input_file.clone()]
            };

        prepare_normalize_table(&bed_files, &args.design_bed, &args.workdir, conn)?;
        generate_new_ref(conn, &output_path)?;

        Ok(())
    }
}

impl CNVRun {
    pub fn run(self, args: GlobalArgs, conn: &Connection) -> Result<()> {
        let (zip_files, bed_files): (Vec<PathBuf>, Vec<PathBuf>) = self
            .input_files
            .iter()
            .cloned()
            .partition(|p| p.extension().and_then(|s| s.to_str()) == Some("zip"));

        for zip_path in &zip_files {
            let extracted_dir = args.workdir.join("extracted");
            let extracted_beds = extract_amplicon_files_from_zip(zip_path, &extracted_dir)?;
            cnv_call(
                &extracted_beds,
                &args,
                &self.reference_coverage_bed,
                self.deletion_threshold,
                self.duplication_threshold,
                conn,
            )?;
        }

        if !bed_files.is_empty() {
            cnv_call(
                &bed_files,
                &args,
                &self.reference_coverage_bed,
                self.deletion_threshold,
                self.duplication_threshold,
                conn,
            )?;
        }
        Ok(())
    }
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    NewRef(NewRef),
    CNVRun(CNVRun),
}

#[derive(Parser)]
pub struct GlobalArgs {
    /// Working directory
    #[arg(long, required = true)]
    workdir: PathBuf,

    /// Panel design BED file (columns: contig_id, GENE, region_id)
    #[arg(long, required = true)]
    design_bed: PathBuf,
}

#[derive(Parser)]
#[command(about = "CNV detection from amplicon depth")]
pub struct Cli {
    #[command(flatten)]
    args: GlobalArgs,
    #[command(subcommand)]
    command: Commands,
}

impl Cli {
    fn run(self) -> Result<()> {
        let Cli { args, command } = self;
        let conn = Connection::open_in_memory()?;

        if args.workdir.exists() {
            bail!("{} already exists!", args.workdir.display())
        }
        fs::create_dir_all(&args.workdir)?;

        match command {
            Commands::NewRef(cmd) => cmd.run(args, &conn)?,
            Commands::CNVRun(cmd) => cmd.run(args, &conn)?,
        };
        Ok(())
    }
}

#[derive(Serialize)]
struct ReportContext {
    samples: BTreeMap<String, SampleReport>,
}

#[derive(Serialize, Default)]
struct SampleReport {
    deletion: Vec<String>,
    duplication: Vec<String>,
    graph: String,
}

/// Writes CLI help to a file named `rtfm.md` in `$PWD` iff run in debug mode
///
#[cfg(debug_assertions)]
fn write_doc() -> Result<()> {
    let command = Cli::command();
    let md = generate_markdown_for_command(command);
    std::fs::write(Path::new("rtfm.md"), md.as_bytes())
        .with_context(|| "I was trying to write rtfm.md...")?;

    Ok(())
}

/// A no-op in release mode
///
#[cfg(not(debug_assertions))]
fn write_doc() -> Result<()> {
    let command = Cli::command();
    let _md = generate_markdown_for_command(command);
    Ok(())
}

fn main() -> Result<()> {
    // No arguments provided? In debug mode, this will write the whole CLI documentation in $PWD/rtfm.md
    if env::args().len() == 1 {
        write_doc()?;
    }
    let cli = Cli::parse();
    cli.run()
}

/// Extract `<sample_name>/*.amplicon.cov.xls` into `<workdir>/<sample_name>.bed`
fn extract_amplicon_files_from_zip(input_zip: &Path, workdir: &Path) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(workdir)?;
    let file =
        File::open(input_zip).with_context(|| format!("Failed to open {}", input_zip.display()))?;
    let mut archive = ZipArchive::new(file)?;
    let mut written_files = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }

        let enclosed = match entry.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };

        // Expects a `<sample_name>/<file>.amplicon.cov.xls` structure
        let components: Vec<_> = enclosed.components().collect();
        if components.len() == 2 {
            let sample_name = components[0].as_os_str().to_string_lossy();
            let file_name = components[1].as_os_str().to_string_lossy();

            if file_name.ends_with(".amplicon.cov.xls") {
                let out_path = workdir.join(format!("{sample_name}.bed"));
                let mut out_file = File::create(&out_path)?;
                io::copy(&mut entry, &mut out_file)?;
                written_files.push(out_path);
            }
        }
    }

    Ok(written_files)
}

fn prepare_normalize_table(
    input_beds: &[PathBuf],
    design_bed: &Path,
    workdir: &Path,
    conn: &Connection,
) -> Result<()> {
    let bed_list_sql = input_beds
        .iter()
        .map(|p| format!("'{}'", p.display()))
        .collect::<Vec<_>>()
        .join(", ");

    // 1. Load the panel and sample coverages via temporary DuckDB views
    conn.execute_batch(&format!(
        r#"
        CREATE TEMP VIEW ref_table AS
        SELECT row_number() OVER () AS index, contig_id, GENE, region_id
        FROM read_csv('{design}', sep='\t');

        CREATE TEMP VIEW cov_table AS
        SELECT region_id, total_reads, parse_filename(filename, true) AS sample_name
        FROM read_csv([{beds}], sep='\t', filename=true, union_by_name=true);

        COPY (
            SELECT * EXCLUDE(index) FROM (
                PIVOT (
                    SELECT ref.index, ref.GENE, ref.contig_id, ref.region_id, cov.total_reads, cov.sample_name
                    FROM ref_table ref
                    JOIN cov_table cov ON cov.region_id = ref.region_id
                ) ON sample_name USING first(total_reads)
            ) ORDER BY index
        ) TO '{workdir}/all_samples_coverage.tsv' (DELIMITER '\t');

        CREATE TEMP VIEW total_read_counts AS
        SELECT sample_name, sum(total_reads) AS total_reads_sum
        FROM cov_table
        GROUP BY sample_name;

        CREATE TEMP VIEW normalized_depth_table AS
        SELECT
            cov.*,
            cov.total_reads / (tot.total_reads_sum - cov.total_reads) AS normalized_depth
        FROM cov_table cov
        JOIN total_read_counts tot ON cov.sample_name = tot.sample_name;
        "#,
        design = design_bed.display(),
        beds = bed_list_sql,
        workdir = workdir.display(),
    ))?;
    Ok(())
}

fn generate_new_ref(conn: &Connection, output_path: &Path) -> Result<()> {
    conn.execute_batch(&format!(
        r#"
            COPY (
                SELECT d.region_id, avg(n.normalized_depth) AS avg_normalized_depth
                FROM normalized_depth_table n
                JOIN ref_table d ON d.region_id = n.region_id
                GROUP BY d.region_id, d.index
                ORDER BY d.index
            ) TO '{ref_out}' (DELIMITER '\t');
            "#,
        ref_out = output_path.display(),
    ))?;
    return Ok(());
}

/// DuckDB analytics pipeline: normalization, pivots, Excel exports and HTML reports
fn cnv_call(
    input_beds: &[PathBuf],
    args: &GlobalArgs,
    reference_bed: &Path,
    deletion_threshold: f64,
    duplication_threshold: f64,
    conn: &Connection,
) -> Result<()> {
    prepare_normalize_table(input_beds, &args.design_bed, &args.workdir, conn)?;

    // 3. CNV detection step (ratio computation and pivoted tables)
    conn.execute_batch(&format!(
        r#"
        CREATE TEMP VIEW reference_coverage_table AS
        SELECT row_number() OVER () AS index, region_id, avg_normalized_depth
        FROM read_csv('{ref_in}', sep='\t');

        CREATE TEMP VIEW ratio_table AS
        SELECT
            r.region_id,
            n.sample_name,
            n.normalized_depth / r.avg_normalized_depth AS ratio
        FROM reference_coverage_table r
        JOIN normalized_depth_table n ON r.region_id = n.region_id;

        CREATE TEMP TABLE final_amplicon_ratio_table AS
        SELECT * EXCLUDE(index) FROM (
            PIVOT (
                SELECT ref.contig_id, ref.region_id, rat.ratio, rat.sample_name, ref.index
                FROM ref_table ref
                JOIN ratio_table rat ON rat.region_id = ref.region_id
            ) ON sample_name USING first(ratio)
        ) ORDER BY index;

        CREATE TEMP TABLE final_gene_ratio_table AS
        SELECT * EXCLUDE(index) FROM (
            SELECT
                contig_id,
                GENE,
                avg(COLUMNS(* EXCLUDE(GENE, contig_id, region_id)))
            FROM (
                PIVOT (
                    SELECT ref.GENE, ref.contig_id, ref.region_id, rat.ratio, rat.sample_name, ref.index
                    FROM ref_table ref
                    JOIN ratio_table rat ON rat.region_id = ref.region_id
                ) ON sample_name USING first(ratio)
            )
            GROUP BY (GENE, contig_id)
        ) ORDER BY index;
        "#,
        ref_in = reference_bed.display(),
    ))?;

    // 4. Excel exports
    export_table_to_excel(
        &conn,
        "final_amplicon_ratio_table",
        &args.workdir.join("amplicon_ratio.xlsx"),
        deletion_threshold,
        duplication_threshold,
    )?;
    export_table_to_excel(
        &conn,
        "final_gene_ratio_table",
        &args.workdir.join("gene_ratio.xlsx"),
        deletion_threshold,
        duplication_threshold,
    )?;

    // 5. HTML reports with embedded charts
    write_cnv_report(
        &conn,
        "final_amplicon_ratio_table",
        "region_id",
        &args.workdir.join("cnv_amplicons_report.html"),
        deletion_threshold,
        duplication_threshold,
        "Amplicon",
        false,
    )?;
    write_cnv_report(
        &conn,
        "final_gene_ratio_table",
        "GENE",
        &args.workdir.join("cnv_genes_report.html"),
        deletion_threshold,
        duplication_threshold,
        "Gene",
        true,
    )?;

    Ok(())
}

/// Fetch the column names of a DuckDB table dynamically via DESCRIBE
fn get_table_columns(conn: &Connection, table_name: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("DESCRIBE {table_name}"))?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(cols)
}

fn export_table_to_excel(
    conn: &Connection,
    table_name: &str,
    output_path: &Path,
    deletion_threshold: f64,
    duplication_threshold: f64,
) -> Result<()> {
    let col_names = get_table_columns(conn, table_name)?;
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();

    let bold_fmt = Format::new().set_bold();
    let red_fmt = Format::new().set_font_color(XLColor::Red);
    let blue_fmt = Format::new().set_font_color(XLColor::Blue);

    for (j, col) in col_names.iter().enumerate() {
        worksheet.write_string_with_format(0, j as u16, col, &bold_fmt)?;
    }

    let mut stmt = conn.prepare(&format!("SELECT * FROM {table_name}"))?;
    let mut rows = stmt.query([])?;
    let mut row_idx: u32 = 1;

    while let Some(row) = rows.next()? {
        for (j, col_name) in col_names.iter().enumerate() {
            let is_sample_col = !matches!(
                col_name.as_str(),
                "index" | "region_id" | "contig_id" | "GENE"
            );

            if is_sample_col {
                if let Ok(val) = row.get::<_, f64>(j) {
                    let rounded = (val * 1000.0).round() / 1000.0;
                    if rounded < deletion_threshold {
                        worksheet.write_number_with_format(row_idx, j as u16, rounded, &red_fmt)?;
                    } else if rounded >= duplication_threshold {
                        worksheet
                            .write_number_with_format(row_idx, j as u16, rounded, &blue_fmt)?;
                    } else {
                        worksheet.write_number(row_idx, j as u16, rounded)?;
                    }
                }
            } else if let ValueRef::Text(bytes) = row.get_ref(j)? {
                worksheet.write_string(row_idx, j as u16, std::str::from_utf8(bytes)?)?;
            }
        }
        row_idx += 1;
    }

    workbook.save(output_path)?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_cnv_report(
    conn: &Connection,
    table_name: &str,
    feature_col: &str,
    output_path: &Path,
    deletion_threshold: f64,
    duplication_threshold: f64,
    x_axis_label: &str,
    x_ticks_as_labels: bool,
) -> Result<()> {
    let col_names = get_table_columns(conn, table_name)?;
    let sample_names: Vec<String> = col_names
        .into_iter()
        .filter(|c| !matches!(c.as_str(), "index" | "region_id" | "GENE" | "contig_id"))
        .collect();

    let mut context = ReportContext {
        samples: BTreeMap::new(),
    };

    for sample in &sample_names {
        let mut points: Vec<(String, f64)> = Vec::new();
        let mut deletions = Vec::new();
        let mut duplications = Vec::new();

        let query = format!(r#"SELECT contig_id, {feature_col}, "{sample}" FROM {table_name}"#);
        let mut stmt = conn.prepare(&query)?;
        let mut rows = stmt.query([])?;

        while let Some(row) = rows.next()? {
            let contig: String = row.get(0)?;
            let feature: String = row.get(1)?;
            let ratio: f64 = row.get(2)?;

            if ratio < deletion_threshold {
                deletions.push(format!("{contig} - {feature} : Ratio = {ratio:.3}"));
            } else if ratio >= duplication_threshold {
                duplications.push(format!("{contig} - {feature} : Ratio = {ratio:.3}"));
            }
            points.push((feature, ratio));
        }

        let graph = plot_cnv_results(
            &points,
            deletion_threshold,
            duplication_threshold,
            x_axis_label,
            "Ratio",
            &format!("{sample} CNV results"),
            x_ticks_as_labels,
        )?;

        context.samples.insert(
            sample.clone(),
            SampleReport {
                deletion: deletions,
                duplication: duplications,
                graph,
            },
        );
    }

    // HTML template embedded at compile time
    let html_template = include_str!("../templates/report.html.j2");
    let mut env = Environment::new();
    env.add_template("report", html_template)?;
    let rendered = env
        .get_template("report")?
        .render(minijinja::Value::from(minijinja::value::Serde(&context)))?;
    fs::write(output_path, rendered)?;

    Ok(())
}

/// Generate the scatter plot in memory and return it PNG base64-encoded
fn plot_cnv_results(
    points: &[(String, f64)],
    deletion_threshold: f64,
    duplication_threshold: f64,
    x_axis_label: &str,
    y_axis_label: &str,
    title_label: &str,
    x_ticks_as_labels: bool,
) -> Result<String> {
    let (width, height) = (1600u32, 400u32);
    let mut rgb_buffer = vec![255u8; (width * height * 3) as usize];

    {
        let root = BitMapBackend::with_buffer(&mut rgb_buffer, (width, height)).into_drawing_area();
        root.fill(&WHITE)?;

        // Ignore NaN/inf: inf (reference with zero depth) makes plotters loop forever
        let max_y = points
            .iter()
            .map(|(_, y)| *y)
            .filter(|y| y.is_finite())
            .fold(2.6_f64, f64::max);

        let mut chart = ChartBuilder::on(&root)
            .caption(title_label, ("sans-serif", 22))
            .margin(15)
            .x_label_area_size(if x_ticks_as_labels { 80 } else { 35 })
            .y_label_area_size(50)
            .build_cartesian_2d(0usize..points.len().max(1), 0.0..max_y)?;

        chart
            .configure_mesh()
            .x_desc(x_axis_label)
            .y_desc(y_axis_label)
            // Never 0: plotters loops indefinitely on an integer axis with max_points = 0
            .x_labels(if x_ticks_as_labels { points.len() } else { 1 })
            .x_label_formatter(&|idx| {
                if !x_ticks_as_labels {
                    return String::new();
                }
                points
                    .get(*idx)
                    .filter(|(_, y)| *y < deletion_threshold || *y >= duplication_threshold)
                    .map(|(label, _)| label.clone())
                    .unwrap_or_default()
            })
            .draw()?;

        // Horizontal threshold lines (deletion, duplication, 2.4)
        for threshold in [deletion_threshold, duplication_threshold, 2.4] {
            chart.draw_series(LineSeries::new(
                [(0, threshold), (points.len(), threshold)],
                &BLACK,
            ))?;
        }

        // Scatter points colored by CNV status (non-finite ratios cannot be plotted)
        chart.draw_series(
            points
                .iter()
                .enumerate()
                .filter(|(_, (_, y))| y.is_finite())
                .map(|(i, (_, y))| {
                    let color = if *y < deletion_threshold {
                        &RED
                    } else if *y >= duplication_threshold {
                        &GREEN
                    } else {
                        &BLUE
                    };
                    Circle::new((i, *y), 4, color.filled())
                }),
        )?;

        root.present()?;
    }

    let img =
        RgbImage::from_raw(width, height, rgb_buffer).context("Failed to convert image buffer")?;
    let mut png_bytes = Cursor::new(Vec::new());
    img.write_to(&mut png_bytes, ImageFormat::Png)?;

    Ok(BASE64.encode(png_bytes.into_inner()))
}
