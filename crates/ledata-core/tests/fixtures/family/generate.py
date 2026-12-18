"""生成电子表格族夹具（方案 P0.6）：同一份合成新格式数据，存成 xlsx / xls / xlsm / xlsb / ods。

- xlsx：openpyxl 写出，内容与 tests/common 的 write_new_format 同构；
- xls / xlsm / xlsb：本机 Excel 另存（COM 自动化，仅 Windows 且装有 Excel 时可用）；
- ods：按 ODF 规范直接写（zip + content.xml），不依赖 Excel。

用法（在仓库根目录，需要 .venv 里的 openpyxl）：
    .venv/Scripts/python crates/ledata-core/tests/fixtures/family/generate.py
"""
import pathlib
import subprocess
import sys
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
STEM = "20260101 000000,Data,fam"

# 三个器件 × 4 个电压点。U、J、亮度、EQE 各用不同的量级，串了列一眼能看出来
DEVICES = [
    ("Site1", [0.0, 1.0, 2.0, 3.0], [0.1, 0.2, 0.3, 0.4], [0.0, 10.0, 20.0, 30.0], [0.0, 1.0, 2.0, 3.0]),
    ("Site2", [0.0, 1.0, 2.0, 3.0], [0.5, 0.6, 0.7, 0.8], [40.0, 50.0, 60.0, 70.0], [4.0, 5.0, 6.0, 7.0]),
    ("Site3", [0.0, 1.0, 2.0, 3.0], [0.9, 1.0, 1.1, 1.2], [80.0, 90.0, 100.0, 110.0], [8.0, 9.0, 10.0, 11.0]),
]
HEADERS = ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)", "PeakWL"]


def rows():
    """表头行 + 每器件 4 行（列序同新格式），器件之间一个全空行。None 是空格子"""
    yield HEADERS
    for index, (site, u, j, lumi, eqe) in enumerate(DEVICES):
        for i in range(4):
            yield [site, u[i], j[i] * 0.5, j[i], None, lumi[i], eqe[i], None]
        if index + 1 < len(DEVICES):
            yield []


def number(value: float) -> str:
    return str(int(value)) if value == int(value) else repr(value)


def write_xlsx(path: pathlib.Path) -> None:
    from openpyxl import Workbook

    wb = Workbook()
    ws = wb.active
    for row in rows():
        ws.append(row)
    wb.save(path)


def write_ods(path: pathlib.Path) -> None:
    def cell(value) -> str:
        if value is None:
            return "<table:table-cell/>"
        if isinstance(value, str):
            return f'<table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>'
        return f'<table:table-cell office:value-type="float" office:value="{number(value)}"><text:p>{number(value)}</text:p></table:table-cell>'

    body = []
    for row in rows():
        if not row:
            body.append(f'<table:table-row><table:table-cell table:number-columns-repeated="{len(HEADERS)}"/></table:table-row>')
        else:
            body.append("<table:table-row>" + "".join(cell(value) for value in row) + "</table:table-row>")
    content = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">\n'
        "<office:body><office:spreadsheet>\n"
        '<table:table table:name="Sheet1">\n' + "\n".join(body) + "\n</table:table>\n"
        "</office:spreadsheet></office:body>\n</office:document-content>\n"
    )
    manifest = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">\n'
        ' <manifest:file-entry manifest:full-path="/" manifest:version="1.2" '
        'manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>\n'
        ' <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>\n'
        "</manifest:manifest>\n"
    )
    # mimetype 必须是第一个条目且不压缩
    with zipfile.ZipFile(path, "w") as ods:
        ods.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.spreadsheet", compress_type=zipfile.ZIP_STORED)
        ods.writestr("META-INF/manifest.xml", manifest, compress_type=zipfile.ZIP_DEFLATED)
        ods.writestr("content.xml", content, compress_type=zipfile.ZIP_DEFLATED)


def convert_with_excel(source: pathlib.Path) -> None:
    # Excel 的 FileFormat：xls=56，xlsb=50，xlsm=52。Excel 的 COM 另存不了 ods，所以 ods 在上面手写。
    # SaveAs 偶发"不能取得 SaveAs 属性"，所以每种格式最多试 3 次
    script = f"""
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$source = '{source}'
$excel = New-Object -ComObject Excel.Application
$excel.Visible = $false
$excel.DisplayAlerts = $false
$failed = $false
try {{
  foreach ($pair in @(@('xls', 56), @('xlsb', 50), @('xlsm', 52))) {{
    $out = $source -replace '\\.xlsx$', ('.' + $pair[0])
    $done = $false
    foreach ($attempt in 1..3) {{
      $wb = $excel.Workbooks.Open($source)
      try {{
        $wb.SaveAs($out, $pair[1])
        $done = $true
      }} catch {{
        Start-Sleep -Milliseconds 500
      }}
      $wb.Close($false)
      if ($done) {{ break }}
    }}
    if ($done) {{ Write-Output ('saved ' + $pair[0]) }} else {{ $failed = $true; Write-Output ('FAILED ' + $pair[0]) }}
  }}
}} finally {{
  $excel.Quit()
  [System.Runtime.Interopservices.Marshal]::ReleaseComObject($excel) | Out-Null
}}
if ($failed) {{ exit 1 }}
"""
    result = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True)
    sys.stdout.write(result.stdout.decode("utf-8", errors="replace"))
    if result.returncode != 0:
        sys.exit("Excel 另存失败（没有 Excel 的机器上只能复现 xlsx 与 ods）")


def main() -> None:
    for stale in HERE.glob(f"{STEM}.*"):
        stale.unlink()
    source = HERE / f"{STEM}.xlsx"
    write_xlsx(source)
    write_ods(HERE / f"{STEM}.ods")
    convert_with_excel(source)
    for path in sorted(HERE.glob(f"{STEM}.*")):
        print(f"{path.name}: {path.stat().st_size} 字节")


if __name__ == "__main__":
    main()
