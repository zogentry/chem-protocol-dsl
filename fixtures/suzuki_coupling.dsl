# Suzuki-Miyaura Coupling of 4-Bromoanisole and Phenylboronic Acid
@version 1.0.0
@vessel "25 mL two-neck round-bottom flask"
@conditions temp=80C duration=120min atmosphere=nitrogen solvent=1,4-dioxane reflux=true

@reagent R1 name="4-Bromoanisole" role=starting formula=C7H7BrO cas=104-92-7 mw=187.036 equiv=1 mass=187mg mmol=1 limiting=true
@reagent R2 name="Phenylboronic acid" role=reagent formula=C6H7BO2 cas=98-80-6 mw=121.93 equiv=1.2 mass=146.3mg mmol=1.2
@reagent R3 name="Potassium carbonate" role=reagent formula=K2CO3 cas=584-08-7 mw=138.205 equiv=2.5 mass=345.5mg mmol=2.5
@reagent C1 name=Pd(PPh3)4 role=catalyst formula=C72H60P4Pd cas=14221-01-3 mw=1155.58 equiv=0.05 mass=57.8mg mmol=0.05
@reagent S1 name="1,4-Dioxane" role=solvent formula=C4H8O2 cas=123-91-1 mw=88.106 volume=5mL
@reagent P1 name="4-Methoxybiphenyl" role=product formula=C13H12O mw=184.238

[Setup]
charge @R1 @R2 @R3 @C1 solvent=1,4-dioxane :: "Purge oven-dried flask with nitrogen and charge substrates, base, catalyst, and degassed 1,4-dioxane (5 mL)."

[Reaction]
heat temp=80C duration=120min :: "Stir vigorously at 80 °C under nitrogen atmosphere for 2 h until TLC confirms consumption of 4-bromoanisole."

[Workup]
cool temp=23C :: "Cool reaction mixture to room temperature."
quench :: "Dilute with saturated aqueous NH4Cl (10 mL)."
extract solvent=etoac :: "Extract aqueous layer with EtOAc (3 x 15 mL)."
wash :: "Wash combined organic layers with brine (15 mL)."
dry :: "Dry over anhydrous Na2SO4."
filter :: "Filter through a pad of Celite."
concentrate :: "Concentrate under reduced pressure."

[Purification]
purify :: "Purify by silica gel column chromatography (hexane/EtOAc 95:5)."
isolate @P1 :: "Isolate white crystalline solid."

@yield product=P1 mass=165.8mg pct=90 purity=98
