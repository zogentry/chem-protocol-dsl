# Intentionally Invalid Procedure (Yield & Equivalences)
@version 1.0.0
@conditions temp=80C duration=60min atmosphere=air solvent=dcm

@reagent R1 name="4-Bromoanisole" role=starting formula=C7H7BrO cas=104-92-9 mw=187.036 equiv=1 mass=187mg mmol=1 limiting=true
@reagent R2 name="Phenylboronic acid" role=reagent formula=C6H7BO2 cas=98-80-6 mw=121.93 equiv=1.2 mass=243.9mg mmol=2
@reagent P1 name="4-Methoxybiphenyl" role=product formula=C13H12O mw=184.238

[Reaction]
heat temp=80C :: "Heat DCM open to air at 80 °C."

[Purification]
isolate @P1 @MISSING :: "Isolate product exceeding 100% theoretical yield."

@yield product=P1 mass=210mg pct=114
