# /// script
# requires-python = ">=3.11"
# dependencies = ["geopolars==0.1.0"]
# ///
"""6 million Overture places through GeoPolars, and the answers in omasheet.

Run from the repository: `demo_data/fetch.sh`, then
`uv run examples/showcase/scripts/geopolars_places_demo.py`.
"""

import os
import shutil
import subprocess
import time
from pathlib import Path

# Polars reads and writes the GeoParquet `geo` key only where asked to.
os.environ["POLARS_GEOPARQUET_READ"] = "1"
os.environ["POLARS_GEOPARQUET_WRITE"] = "1.1"

import geopolars as gpl
import polars as pl

ROOT = Path(__file__).resolve().parents[3]
PLACES = ROOT / "demo_data/overture_places.parquet"
OUT = ROOT / "target/geopolars-demo"
OMASHEET = os.environ.get("OMASHEET") or shutil.which("omasheet") or str(ROOT / "target/debug/omasheet")
# Europe's equal-area grid, in metres.
METRES = "EPSG:3035"

start = time.perf_counter()


def step(title):
    print(f"\n== {title}  [{time.perf_counter() - start:.1f}s]", flush=True)


def lonlat(column):
    return gpl.to_crs(column, "OGC:CRS84")


OUT.mkdir(parents=True, exist_ok=True)

step("1. Read the places, only the columns wanted, and reproject them all")
places = (
    pl.scan_parquet(PLACES)
    .filter(pl.col("confidence") > 0.7, pl.col("operating_status").ne_missing("permanently_closed"))
    .select(
        pl.col("names").struct.field("primary").alias("Name"),
        pl.col("basic_category").alias("Kind"),
        pl.col("addresses").list.first().struct.field("country").alias("Country"),
        pl.col("addresses").list.first().struct.field("locality").str.to_titlecase().alias("Town"),
        gpl.to_crs(gpl.from_wkb("geometry", gpl.PointXY), METRES).alias("At"),
    )
    .with_columns(gpl.x("At").alias("E"), gpl.y("At").alias("N"))
    .collect(engine="streaming")
)
print(f"{places.height:,} places, {places.estimated_size('mb'):,.0f} MB")

step("2. Hotspots: every 1 km square, what is in it and how tightly")
hotspots = (
    places.lazy()
    .group_by((pl.col("E") // 1000).alias("I"), (pl.col("N") // 1000).alias("J"))
    .agg(
        pl.len().alias("Places"),
        pl.col("Kind").n_unique().alias("Kinds"),
        pl.col("Kind").is_in(["restaurant", "cafe", "coffee_shop", "bar"]).mean().alias("Food"),
        pl.col("Kind").drop_nulls().mode().sort().first().alias("Commonest"),
        pl.col("Country").drop_nulls().mode().sort().first().alias("Country"),
        pl.col("Town").drop_nulls().mode().sort().first().alias("Place"),
        pl.col("E").mean(),
        pl.col("N").mean(),
    )
    .top_k(500, by="Places")
    .sort("Places", descending=True)
    .with_columns(lonlat(gpl.point("E", "N", crs=METRES)).alias("Centre"))
    .select("Place", "Centre", "Country", "Places", "Kinds", "Food", "Commonest")
    .collect()
)
print(hotspots.head(8))

step("3. London, square by square: within 10 km of Charing Cross")
charing_cross = gpl.to_crs(gpl.point(pl.lit(-0.1276), pl.lit(51.5072), crs="OGC:CRS84"), METRES)
london = (
    places.lazy()
    .filter(gpl.distance("At", charing_cross) < 10_000)
    .group_by((pl.col("E") // 1000).alias("I"), (pl.col("N") // 1000).alias("J"))
    .agg(
        pl.len().alias("Places"),
        pl.col("E").mean(),
        pl.col("N").mean(),
    )
    .sort("Places", descending=True)
    .select(lonlat(gpl.point("E", "N", crs=METRES)).alias("Centre"), "Places", "I", "J")
    .collect()
)
# The data names no districts: each of these names the square it lies in.
districts = {
    "Soho": (-0.1337, 51.5137), "City": (-0.0899, 51.5134), "Camden": (-0.1426, 51.5390),
    "Islington": (-0.1033, 51.5362), "Shoreditch": (-0.0777, 51.5265), "Canary Wharf": (-0.0194, 51.5045),
    "Brixton": (-0.1145, 51.4626), "Clapham": (-0.1380, 51.4620), "Chelsea": (-0.1687, 51.4875),
    "Kensington": (-0.1919, 51.5009), "Hammersmith": (-0.2239, 51.4927), "Paddington": (-0.1759, 51.5154),
    "Hampstead": (-0.1781, 51.5560), "Hackney": (-0.0553, 51.5450), "Peckham": (-0.0690, 51.4740),
}
square = {}
for district, (lon, lat) in districts.items():
    at = gpl.to_crs(gpl.point(pl.lit(lon), pl.lit(lat), crs="OGC:CRS84"), METRES)
    i, j = pl.select((gpl.x(at) // 1000).alias("I"), (gpl.y(at) // 1000).alias("J")).row(0)
    square[i, j] = district
names = [square.get((i, j)) for i, j in london.select("I", "J").iter_rows()]
london = london.with_columns(pl.Series("Place", names, pl.String)).select("Place", "Centre", "Places")

step("4. Pharmacy deserts: each pharmacy's nearest other one, a spatial self-join")
CELL = 25_000
chemists = (
    places.lazy()
    .filter(pl.col("Kind") == "pharmacy_and_drug_store")
    .with_row_index("Id")
    .with_columns((pl.col("E") // CELL).alias("I"), (pl.col("N") // CELL).alias("J"))
)
around = pl.LazyFrame({"DI": [-1.0, 0.0, 1.0]}).join(pl.LazyFrame({"DJ": [-1.0, 0.0, 1.0]}), how="cross")
# Each pharmacy looks in its own 25 km square and the eight about it.
looking = chemists.join(around, how="cross").with_columns(
    (pl.col("I") + pl.col("DI")).alias("I"), (pl.col("J") + pl.col("DJ")).alias("J")
)
nearest = (
    looking.join(chemists.select("I", "J", pl.col("Id").alias("Other"), pl.col("At").alias("There")), on=["I", "J"])
    .filter(pl.col("Id") != pl.col("Other"))
    .with_columns(gpl.distance("At", "There").alias("Metres"))
    .group_by("Id")
    .agg(pl.col("Metres").min())
)
deserts = (
    chemists.join(nearest, on="Id")
    # Within the square's reach, so that the answer is certain.
    .filter(pl.col("Metres") <= CELL)
    .top_k(500, by="Metres")
    .sort("Metres", descending=True)
    .select(lonlat("At").alias("Where"), "Name", "Town", "Country", (pl.col("Metres") / 1000).alias("Km"))
    .collect(engine="streaming")
)
print(deserts.head(8))

step("5. Write the answers as GeoParquet")
hotspots.write_parquet(OUT / "hotspots.parquet")
deserts.write_parquet(OUT / "deserts.parquet")
london.write_parquet(OUT / "london.parquet")

step("6. omasheet opens them, with maps")
omx = """// Six million places, asked three questions.
//
// Overture Maps gathers the world's shops, cafes, stations, surgeries and the
// rest into one open table, and this is Europe's share of it. GeoPolars reads
// it, moves every point from degrees onto Europe's equal-area grid in metres,
// does the counting and measuring, and writes its answers back as GeoParquet.
// omasheet opens those files as they are: no export, no CSV, and a point is
// still a point.
//
// Written by examples/showcase/scripts/geopolars_places_demo.py, which overwrites this file
// each time it runs.

// The source, untouched: every place as Overture publishes it, read from the
// Parquet file in place. Nothing is loaded that you do not scroll to. The
// answers below keep only places with a confidence over 0.7 that are not
// permanently closed.
=view Places := dataframe['../../demo_data/overture_places.parquet']

// Where is Europe busiest? The continent is cut into squares 1 km on a side
// and the 500 fullest are kept, fullest first. Place is the town most of its
// addresses name, Centre the average position of what is in it, Kinds how
// many sorts of business share the square, Food the fraction that are
// restaurants, cafes, coffee shops or bars, and Commonest the sort there is
// most of.
=view Hotspots := dataframe['hotspots.parquet']

Place     : String
Centre    : GPS
Country   : String
Places    : Integer
Kinds     : Integer
Food      : Float[.2f]
Commonest : String

=end view

// Where is it a long way to the next pharmacy? Each pharmacy is measured
// against every other in its own 25 km square and the eight around it, a
// spatial join of the table with itself, and keeps its shortest distance.
// These are the 500 loneliest, Km being the straight-line distance to the
// nearest other one. A pharmacy with no other within 25 km is left out, since
// the search cannot say how far its neighbour is.
=view Deserts := dataframe['deserts.parquet']

Where   : GPS
Name    : String
Town    : String
Country : String
Km      : Float[.2f]

=end view

// London up close: every square kilometre within 10 km of Charing Cross, with
// how many places it holds. Place names the squares that fifteen well-known
// districts fall in; the data has no districts of its own, so the script
// supplies them.
=view London := dataframe['london.parquet']

Place  : String
Centre : GPS
Places : Integer

=end view

// The same squares as a map. The contours join squares of equal crowding over
// a street map, so the West End and the City stand up as two peaks. In the
// plot settings, set Contours to None to see the squares and district names
// alone.
=plot Density

type: contour
data: London
x: Place
y: Places
title: Places in each square kilometre of London
width: 720
height: 560
levels: 6
map: detail mono muted
"""
# The closing count is of OMX itself: neither comments nor blank lines.
lines = sum(1 for line in omx.splitlines() if line.strip() and not line.startswith("//"))
(OUT / "places.omx").write_text(f"{omx}\n// All of the above, comments and blank lines aside: {lines} lines of OMX.\n")
subprocess.run([OMASHEET, "lint", str(OUT / "places.omx")], check=True)
step(f"Done: open {OUT / 'places.omx'} and press F7")

=end plot
