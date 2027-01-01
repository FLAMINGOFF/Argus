"""Generate the original two-column research fixture used in offline tests."""
from pathlib import Path
from reportlab.pdfgen.canvas import Canvas
from reportlab.lib.pagesizes import letter
from reportlab.lib.utils import simpleSplit

title = "Time Windows for Cloud Change Reviews"
path = Path(__file__).resolve().parents[1] / "examples" / "two-column.pdf"
pdf = Canvas(str(path), pagesize=letter, invariant=True, pageCompression=1)
pdf.setAuthor("Argus Example Studio")
pdf.setTitle(title)
pdf.setSubject("Fictional paper for citation and layout checks")

for index, columns in enumerate([
    [
        [
            ("Research question", "Can a fixed review window reduce duplicate notices while preserving evidence of late cloud configuration changes?"),
            ("Method", "Group change observations by stable record identifier and evaluation window. Store the time an observation arrived separately from its publication time."),
            ("Review sequence", "The reviewer first reads the earlier frame. The later frame includes only the material that had reached the inbox by its cutoff. A duplicate observation keeps its original reference.")
        ],
        [
            ("Dataset", "Cedar Ledger is a set of fictional configuration notices recorded by two imaginary test projects."),
            ("Implementation", "Each project owns a local journal of observations. The journal keeps all revisions and associates an observation with an earlier entry only when both use the same identifier."),
            ("Scope", "The example covers batch delivery to a local inbox. The test does not include a shared or distributed clock.")
        ],
    ],
    [
        [
            ("Conclusion", "In the Cedar Ledger example, duplicate notices shared a single review item. A later correction retained a link to the previous evidence."),
            ("Practice", "Keep a separate arrival timestamp in cloud change reports and use it when recreating the evidence available to a reviewer."),
            ("Interpretation", "A change in a source document can update the active review item. A reader can still compare the correction with the earlier text.")
        ],
        [
            ("Limitations", "Only two simulated projects were studied. The example provides no estimate of impact in production systems."),
            ("Reproduction", "Replay the local journal with and without duplicate messages. Compare the identifiers and the cited revision at each cutoff."),
            ("Provenance", "The names, records and observations in this example were created for software tests. No external service supplied data.")
        ],
    ],
]):
    pdf.setFillColorRGB(.02,.35,.33)
    pdf.setFont("Helvetica-Bold",10)
    pdf.drawString(52,733,"SYSTEMS RESEARCH     /     FICTIONAL STUDY                                         ARGUS EXAMPLE STUDIO")
    pdf.setFillColorRGB(.05,.12,.17)
    pdf.setFont("Helvetica-Bold",21)
    pdf.drawString(52,682,title)
    pdf.setFont("Helvetica",11)
    pdf.drawString(52,655,"Cloud change management     /     December 2026")
    heights = [594,594]
    for section in range(3):
        for col, items in enumerate(columns):
            x = 52 + 265 * col
            head, paragraph = items[section]
            y = heights[col]
            pdf.setFillColorRGB(.02,.33,.31)
            pdf.setFont("Helvetica-Bold",13)
            pdf.drawString(x,y,head)
            pdf.setFillColorRGB(.09,.14,.18)
            pdf.setFont("Times-Roman",12)
            y -= 24
            for line in simpleSplit(paragraph,"Times-Roman",12,232):
                pdf.drawString(x,y,line)
                y -= 17
            heights[col] = y-32
    pdf.setFont("Helvetica",10)
    pdf.drawString(52,45,"Cedar Ledger     /     Offline methods series")
    pdf.drawRightString(556,45,str(101 + index))
    pdf.showPage()

pdf.save()
