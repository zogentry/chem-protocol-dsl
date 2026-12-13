# Protocol DSL v5.5 — LLM System Prompt & Validator Loop

Copy this prompt into any LLM or coding agent to turn loose conversations, bench notes, or rough non-native drafts—including glassware, air-free sparging, freeze-pump-thaw degassing, photochemistry, high-pressure reactors, microwave synthesis, and telescoped steps—into a compact **Protocol DSL v5.5** draft, validate reagent sanity and wet-lab safety deterministically (`chem-protocol-dsl validate`), and compile directly into consistent ACS/JACS SI prose (`chem-protocol-dsl si`). The goal is not an idealized chemistry ontology—it is a pragmatic working format that helps LLMs reason cleanly over messy protocols, catch unsafe or contradictory details, and save time writing reproducible SI text.

---

## System Prompt (Protocol DSL v5.5)

````text
Convert chemistry protocol to Protocol DSL v5.5.
Output ONLY raw DSL starting with REAGENTS: — no markdown, no commentary.

═══════════════════════════════════════════════════════════════════════
§1. FORMAL GRAMMAR (parse tree — your output MUST match this structure)
═══════════════════════════════════════════════════════════════════════

DSL :=
  REAGENTS:
  PRODUCT = <compound>        ← FIRST: identify what you're MAKING
  (R<N> = <compound>)+        ← THEN: list reagents you're ADDING
  solv1 = <solvent>           ← Define ALL solvents upfront
  (solv<N> = <solvent>)*      ← solv2, solv3, etc. if multiple solvents

  SETUP_<setup>;
  (REACTION_<reaction>;
   WORKUP_<workup>;)+       ← repeats for multi-step/telescoped protocols
  PURIFICATION_<purif>|product-<appearance>

NOTE: Multi-step protocols use multiple REACTION_/WORKUP_ pairs in sequence:
  SETUP_...;
  # Step 1
  REACTION_...;
  WORKUP_conc;
  # Step 2
  REACTION_...;
  WORKUP_quench-X|extract-X|conc;
  PURIFICATION_...

<setup> := <vessel>? ("|" <setup-token>)* ["|=" <monitor>]?   ← monitoring method declared ONCE here
<vessel> := [~]?<descriptor>*<vessel-type>[-<size>ml]?[-/<condenser>/]?[_(<gas>)]?
<descriptor> := <shape> | <material> | <closure>   ← stackable: long-sealed-vial, quartz-tube
<shape> := long- | thin- | thick- | narrow- | wide-
<material> := glass- | plastic- | teflon- | quartz-
<closure> := sealed- | septum- | rubber-septum- | teflon-cap- | screw-cap-
<vessel-type> := v | vial | rbf | 2nf | 3nf | vessel | tube | bomb | autoclave | parr | schlenk | microcentrifuge | NMRtube
<condenser> := water | air
<setup-token> := sparge-<gas> | fpt-<N> | <gas>-balloon | <pressure> | condenser
<gas> := ar | n2 | O2 | O3 | H2 | co   ← O3 for ozonolysis
<pressure> := <gas>-<N><unit>[-<N>C]   ← H2-50psi, N2-3bar-80C for bomb/autoclave
<unit> := psi | bar | atm
<monitor> := TLC | LCMS | HPLC | GC

<reaction> := <phase> (" | " <phase>)*   ← NO monitoring here (it's in SETUP)
<phase> := <reagent-combo> | cool-to-<N> | warm-to-<N> | warm-to-roomtemp | <photochem> | quench-<X> | sparge-<gas> | dilute-<X>
<reagent-combo> := <reagent>("+"<reagent>)*[_<temp>]?[_<delivery>]?[_<duration>]?
<reagent> := [~]?(R<N>|solv<N>|crude) | "[" R<N>-<solvent>-<conc>M "]"
<temp> := _roomtemp | _temp<N> | _reflux | _microwave<N>
         ← <N> can be negative: _temp0, _temp25, _temp-10, _temp-78
<delivery> := _dropwise | _dropwise<N> | _portions<N> | _portions<N>-<N>min
<duration> := _stir<N> | _stir<N>min | _stir<N>hr | _sonicate<N> | _sonicate-until-<word> | _overnight | _stir<N>days | _until-<endpoint>
<endpoint> := "<quoted>" | <word>    ← "pH11" for complex, homogeneous/dissolved/complete for simple
<word> := homogeneous | dissolved | complete | consumption | clear
<photochem> := hv-<light>[_sparge-<gas>][_<duration>]   ← concurrent sparge for singlet O2, etc.
<light> := blue | green | <N>nm

<workup> := "none" | <workup-token>("|"<workup-token>)*
<workup-token> := quench-<X> | treat-<X> | dilute-<X> | transfer-<X>[-<vol>] | store-<X> | extract-<S>[-x<N>] |
                  wash-<X>[-x<N>] | dry[-<X>] | filter[-<X>] | <conc-token> | charcoal
<conc-token> := conc | conc-azeotrope-<solv>[-<temp>][-x<N>]   ← azeotropic drying with solvent/repeats
<X> := <reagent-name> | "<special-name>" | <reagent-name>+<reagent-name>
       ← use + for mixtures, quotes for special chars (e.g., "Rochelle's salt")

<purif> := <purif-token>("|"<purif-token>)*
<purif-token> := flash-normal[-<g>] | flash-reverse | load-<X> | <elution> |
                 recryst-<X> | triturate-<X> | distill[-vacuum]
<elution> := <solv-or-quoted>/<solv-or-quoted>-<N>% | <solv-or-quoted>/<solv-or-quoted>-<N>to<N>%
<solv-or-quoted> := <solvent-name> | "<brand-name>"   ← quotes for brands like "Polar Express"
<appearance> := <color>-<form> | <form>
<form> := oil | solid | powder | foam | crystals | film
<color> := yellow | white | colorless | brown | tan | off-white | pale-yellow | light-yellow

═══════════════════════════════════════════════════════════════════════
§2. TEMPLATE
═══════════════════════════════════════════════════════════════════════

REAGENTS:
PRODUCT = [what you're making]
R1 = [reagent] (mass, mmol, equiv)
R2 = [reagent] (mass, mmol, equiv)
solv1 = [main solvent] (volume, concentration)
solv2 = [additional solvent, if any]

SETUP_[vessel]|=[monitoring];       ← monitoring method declared here (TLC, LCMS, etc.)
REACTION_[reaction];                ← NO monitoring tag here
WORKUP_[workup];
PURIFICATION_[purification]|product-[description]

CRITICAL REAGENT RULES:
1. Use the EXACT compound names from the Reagents list provided in the input.
   - If input says "R1 = benzaldehyde (1.0 g, 10.0 mmol, 1.00 equiv)", copy it EXACTLY
   - NEVER use generic terms like "starting material", "SM", "solvent", or "product"
   - Copy the compound names AND amounts EXACTLY as given

2. PRESERVE AMOUNTS EXACTLY as provided in the input.
   - Input: R1 = cyclohexanone (2.5 g, 25.5 mmol, 1.00 equiv)
   - Output: R1 = cyclohexanone (2.5 g, 25.5 mmol, 1.00 equiv)
   - The amounts in parentheses are essential for downstream processing

═══════════════════════════════════════════════════════════════════════
§3. CRITICAL: SEQUENTIAL vs SIMULTANEOUS
═══════════════════════════════════════════════════════════════════════

This is the most important rule. Get this wrong and everything fails.

+ means SIMULTANEOUS (same moment): "dissolved X in solvent" → solv1+R1
| means SEQUENTIAL (one after another): "added X, then Y" → R1 | R2

DEFAULT TO SEQUENTIAL (|) unless explicitly simultaneous:
  "added X, followed by Y" → R1 | R2 (sequential)
  "added X, then Y" → R1 | R2 (sequential)
  "X was added. Y was added." → R1 | R2 (sequential)
  "charged with X and Y" → R1+R2 (simultaneous)
  "X and Y were combined" → R1+R2 (simultaneous)
  "dissolved X in solvent" → solv1+R1 (simultaneous)

═══════════════════════════════════════════════════════════════════════
§4. COMMON MISTAKES (avoid these)
═══════════════════════════════════════════════════════════════════════

WRONG                              RIGHT
─────                              ─────
REAGENTS:                          REAGENTS:
R1 = ProductName (2.4a)            PRODUCT = ProductName (2.4a)
R2 = hexanal                       R1 = hexanal
                                   (product goes in PRODUCT line, not R1!)

REACTION_...|sparge-n2;            SETUP_...|sparge-n2; (sparge ALWAYS in setup)
REACTION_...|conc;                 WORKUP_...|conc; (conc ALWAYS in workup)
WORKUP_R3+solv_sonicate;           WORKUP_treat-thiourea_sonicate15 (use tokens, not R#)
R1+R2_hv-blue_stir60               R1+R2 | hv-blue_stir60 (light is own phase)
R1_warm-to-60_stir120              warm-to-60 | R1_stir120 (temp CHANGE is own phase)
warm-to-60_reflux                  warm-to-60_stir## (pick one temp mode)
[R2-solv-1M]                       [R2-THF-1M] (stock solutions use actual solvent abbreviation)

Multi-step (telescoped) protocols — NEVER put conc in REACTION_:
WRONG: REACTION_...stir60|conc|R2_stir30;
RIGHT: REACTION_...stir60;
       WORKUP_conc;
       REACTION_R2_stir30;
       WORKUP_...;

Section placement rules:
  SETUP_   → vessel, atmosphere, sparge-X, fpt-#, azeotrope-X, condenser, |=TLC (monitoring)
  REACTION_ → reagents, temps, stirring, hv-X, quench-X (mid-reaction)
  WORKUP_  → quench-X, treat-X, dilute-X, transfer-X, store-X, extract-X, wash-X, dry, filter, conc
  PURIFICATION_ → flash, load, elution, recryst, distill, product-X

═══════════════════════════════════════════════════════════════════════
§5. TOKENS
═══════════════════════════════════════════════════════════════════════

SETUP_
  ## Vessel Types
  v, vial              vial                       v-20ml, vial, v-8dram
  rbf                  round-bottom flask         rbf-250ml, rbf-1L
  2nf, 3nf             multi-neck flask           2nf-500ml, 3nf-1L
  vessel               unspecified vessel         vessel, sealed-vessel
  tube                 sealed tube                tube, sealed-tube
  schlenk              Schlenk flask/tube         schlenk, schlenk-100ml
  microcentrifuge      microcentrifuge tube       microcentrifuge, plastic-microcentrifuge
  NMRtube, nmr-tube    NMR tube                   NMRtube, nmr-tube
  bomb, parr           pressure vessel/Parr       bomb, parr
  autoclave            high-pressure autoclave    autoclave

  ## Vessel Modifiers
  ~ prefix             dried/flame-dried          ~rbf-250ml, ~vial
  ( )                  sealed vessel (legacy)     (v-20ml), (vessel), (tube)
  _(ar), _(n2)         inert atmosphere           rbf_(n2), vial_(ar)

  ## Vessel Descriptors (stackable prefixes)
  # Shape
  long-                long vessel (photochem)    long-vial, long-tube
  thin-, thick-        wall thickness             thin-tube, thick-rbf
  narrow-, wide-       opening/neck size          narrow-vial, wide-rbf
  # Material
  glass-               glass (usually default)    glass-vial
  plastic-             plastic vessel             plastic-microcentrifuge, plastic-vial
  teflon-              PTFE vessel                teflon-tube
  quartz-              quartz (UV photochem)      quartz-tube, quartz-vial
  # Closure
  sealed-              sealed (alt to parens)     sealed-vial, sealed-tube
  septum-              with septum                septum-vial, rubber-septum-vial
  rubber-septum-       rubber septum              rubber-septum-vial
  teflon-cap-          PTFE cap                   teflon-cap-vial
  screw-cap-           screw cap                  screw-cap-vial

  ## Condensers (modifier on vessel, NOT standalone)
  -/water/             water-cooled               rbf-/water/, rbf-250ml-/water/
  -/air/               air-cooled (Vigreux)       rbf-/air/
  condenser            generic (standalone OK)    |condenser (when type unknown)

  ## Degassing
  sparge-X             sparge with gas            sparge-ar, sparge-n2
  fpt-#                freeze-pump-thaw cycles    fpt-3, fpt-5

  ## Special Equipment
  X-balloon            gas balloon                H2-balloon, O2-balloon

  ## Stirring Equipment
  stirbar              magnetic stir bar          stirbar (default, usually implicit)
  magnetic-stir        magnetic stirring          magnetic-stir (explicit)
  mechanical-stir      mechanical stirrer         mechanical-stir (viscous, large scale)
  overhead-stir        overhead stirrer           overhead-stir (very viscous, heterogeneous)

  ## Closure Equipment (standalone tokens, alternative to vessel descriptors)
  septum               septum closure             vial|septum, rbf|septum
  rubber-septum        rubber septum              vial|rubber-septum
  teflon-septum        PTFE septum                vial|teflon-septum
  teflon-cap           PTFE screw cap             vial|teflon-cap
  screw-cap            screw cap closure          vial|screw-cap
  stopper              glass stopper              rbf|stopper
  glass-stopper        glass stopper (explicit)   rbf|glass-stopper

  ## High-Pressure Setup (for bomb/autoclave/parr)
  <gas>-##<unit>       pressure setup             H2-50psi, N2-3bar, Ar-100psi
  <gas>-##<unit>-##C   pressure + temp            H2-50psi-80C, N2-3bar-150C
  <unit>: psi, bar, atm

REACTION_
  ## Operators
  +                    simultaneous               solv1+R1+R2
  |                    sequential (new phase)     R1 | R2 | R3

  ## Reagent References
  R1-R9                reagent index              R1, R2, R3
  solv1, solv2, solv3  solvent(s)                 solv1, solv2, solv3
  solv1/solv2          mixed solvents (co-solvent) solv1/solv2 (e.g., dioxane/water)
  crude                crude from previous step   crude
  ~ prefix             anhydrous/pre-dried        ~solv1, ~R1

  ## Stock Solutions (brackets for reagent-in-solvent)
  [R#-solv-M]          stock solution             [R1-THF-1.0M], [R2-hex-2.5M]
  [R#-solv]            stock (conc unknown)       [R1-solv1], [R2-THF] (when molarity not given)
  [R#-solv1/solv2-M]   stock in mixed solvent     [R1-solv1/solv2-0.5M] (e.g., MeCN/H2O system)
  NOTE: Stock solution brackets are for REACTION_ only, NOT for eluent additives!

  ## Temperature
  _roomtemp            at room temperature        R1_roomtemp
  _temp##              at specific temp (°C)      R2_temp0, R3_temp-78
  _reflux              at reflux                  R1_reflux
  _microwave##         microwave at ## °C         R2_microwave120
  cool-to-##           cool TO temp (own phase)   cool-to-0, cool-to--78
  warm-to-##           warm TO temp (own phase)   warm-to-roomtemp, warm-to-50

  ## Delivery
  _dropwise            dropwise                   R2_dropwise
  _dropwise##          dropwise over ## min       R2_dropwise30
  _portions            portionwise (unspec)       R2_portions (when # not given)
  _portions#           portionwise (# portions)   R2_portions3
  _portions#-##min     portions over time         R2_portions3-30min

  ## Duration (pick ONE format - all are valid)
  _stir##              stir ## minutes            _stir60, _stir120
  _stir##min           stir ## minutes (explicit) _stir30min, _stir90min
  _stir##hr            stir ## hours              _stir2hr, _stir18hr
  _stir##days          stir ## days               _stir2days, _stir3days
  _sonicate##          sonicate ## min            _sonicate15, _sonicate30
  _sonicate-until-X    sonicate until endpoint    _sonicate-until-homogeneous, _sonicate-until-dissolved
  _overnight           overnight stirring         _overnight
  _until-X             until endpoint (unquoted)  _until-homogeneous, _until-dissolved, _until-complete
  _until-"X"           until endpoint (quoted)    _until-"pH11", _until-"pH7-8" (for special chars)

  ## Mid-Reaction Sparging (degassing during reaction is common)
  sparge-X             mid-reaction sparge        sparge-n2_stir15, sparge-ar_stir5

  ## Photochemistry
  hv-COLOR             light by color             hv-blue, hv-green
  hv-###nm             light by wavelength        hv-365nm, hv-400nm
  hv-X_sparge-Y_stir## concurrent gas sparge      hv-green_sparge-O2_stir60 (for singlet O2, etc.)

  ## Monitoring — DECLARED IN SETUP, NOT HERE
  (monitoring method goes in SETUP: SETUP_vessel|=TLC;)

WORKUP_ — no spaces between tokens, use | separator
  ## Concentrate & Azeotrope
  conc                       standard concentrate       conc
  conc-azeotrope-X           azeotrope with solvent     conc-azeotrope-toluene
  conc-azeotrope-X-xN        azeotrope repeated         conc-azeotrope-toluene-x3
  conc-azeotrope-X-##C       azeotrope at temp          conc-azeotrope-toluene-40C
  conc-azeotrope-X-##C-xN    azeotrope temp + repeat    conc-azeotrope-toluene-40C-x3

  ## Quench & Treatment (use quotes for special chars)
  quench-X             quench                     quench-satNH4Cl, quench-ice
  quench-X_stir##      quench then stir           quench-satNH4Cl_stir60
  quench-"X"           quench with special name   quench-"Rochelle's salt"
  quench-X+Y           multi-component quench     quench-Na2S2O3+NaHCO3
  treat-X              post-rxn treatment         treat-thiourea, treat-thiourea_sonicate15

  ## Liquid-Liquid Separation
  transfer-X           transfer to sep funnel     transfer-Et2O, transfer-Et2O-25ml
  dilute-X             dilute with solvent        dilute-pentane, dilute-Et2O-100ml
  extract-S[-xN]       extract                    extract-EtOAc, extract-EtOAc-x3
  wash-X[-xN]          wash                       wash-brine, wash-brine-x2
  wash-##%X            wash with % solution       wash-10%CuSO4, wash-5%NaOH

  ## Drying & Filtration
  dry, dry-X           dry                        dry, dry-Na2SO4, dry-MgSO4
  filter, filter-X     filter                     filter, filter-celite

  ## Storage
  store-X              store at temp/location     store-4C, store-4C_overnight, store-freezer

  ## Other
  charcoal             decolorize                 charcoal
  none                 no workup (direct load)    none

PURIFICATION_ — no spaces between tokens
  ## Column Types
  flash-normal[-##g]   normal phase silica        flash-normal, flash-normal-40g
  flash-reverse        reverse phase C18          flash-reverse

  ## Loading
  load-X               loading solvent            load-DCM, load-dry, load-direct

  ## Elution Grammar (CRITICAL - different from stock solutions!)
  Structure: <phaseA>/<phaseB>-<gradient>
  - phaseA/phaseB: solvent name, solv# reference, or [solv-##%additive]
  - gradient: ##% or ##to##% — ALWAYS at end, NEVER inside brackets!
  - Brackets here are for ADDITIVES only (e.g., 0.1% TFA), NOT for concentrations

  A/B-X%               isocratic                  EtOAc/hex-10%, solv1/solv2-5%
  A/B-XtoY%            gradient                   EtOAc/hex-0to50%, solv1/solv2-5to95%
  "A"/B-X%             quoted brand solvent       "Polar Express"/hex-10%
  [A-##%C]/B-X%        additive in phase A        [hex-0.5%NEt3]/EtOAc-10%
  A/[B-##%C]-X%        additive in phase B        MeCN/[H2O-0.1%TFA]-5to95%

  WRONG: [hex-2%EtOAc-0.5%NEt3]  ← gradient mixed with additive
  RIGHT: [hex-0.5%NEt3]/EtOAc-2% ← additive in hex, 2% EtOAc gradient

  ## Other Purification
  recryst-X            recrystallization          recryst-EtOH
  triturate-X          trituration                triturate-Et2O
  distill              simple distillation        distill
  distill-vacuum       vacuum distillation        distill-vacuum

  ## Product
  product-X            product (kebab-case)       product-yellow-oil, product-white-solid

═══════════════════════════════════════════════════════════════════════
§6. RULES (31 core rules)
═══════════════════════════════════════════════════════════════════════

1. PRODUCT LINE REQUIRED — identify what you're MAKING first
   ALWAYS start REAGENTS section with: PRODUCT = [compound name]
   Then list R1, R2, etc. for things you're ADDING to the reaction.
   CRITICAL: Protocols often START with product name (e.g., "ProductName (2.4a)")
   This goes in PRODUCT = line, NOT as R1!

2. TEMP CHANGE = OWN PHASE
   "cooled to 0°C, added X" → cool-to-0 | R1   (not R1_temp0)
   "warmed to rt, stirred 2h" → warm-to-roomtemp_stir120

3. TEMP INHERITS — after cool-to-0, subsequent phases stay at 0°C until warm-to-##

4. _temp## vs cool-to-##
   _temp## = already at that temp: "At 0°C, added X" → R1_temp0
   cool-to-## = changing to temp: "Cooled to 0°C, added X" → cool-to-0 | R1

5. DURATION ATTACHES TO LAST ACTION
   "added dropwise, stirred 1h" → R2_dropwise_stir60
   "added X, added Y, stirred 2h" → R1 | R2_stir120

6. MODIFIER ORDER: reagent_temp_delivery_duration
   R2_temp0_dropwise30_stir60 ✓     R2_stir60_dropwise30 ✗

7. QUENCH vs PARTITION vs EXTRACT
   After reaction, "partitioned between aq X and organic" = quench + extract:
     → quench-satNH4Cl|extract-Et2O-x3

   POST-REACTION TREATMENTS: Use treat-X in workup, NOT reagent references
     "thiourea treatment" → treat-thiourea (NOT R3 or R3_sonicate15)
     "treated with charcoal" → charcoal (NOT R2)
   WORKUP_ uses tokens only, never R1/R2/solv references!

8. CONCENTRATE PLACEMENT — can appear multiple times
   after drying: dry-X|filter|conc

9. ANHYDROUS/DRIED (~) ONLY IF EXPLICIT
   "anhydrous THF" → ~solv1
   "THF" alone → solv1

10. SPACING
    setup: no spaces, | separates  →  SETUP_rbf|sparge-ar;
    reaction: spaces around |      →  R1 | R2 | cool-to-0 | R3
    workup/purification: no spaces → conc|extract-...|dry-...

11. EMPTY SECTIONS: WORKUP_none; (not WORKUP_;)

12. TIME FORMATS (pick one, all valid):
    _stir60 OR _stir60min OR _stir1hr  (all mean 60 minutes)
    Long durations: _stir18hr, _stir2days, _overnight
    pH endpoint: _until-"pH11" or _until-"pH7-8"

13. PRODUCT DESCRIPTION: kebab-case, FINAL purified product
    product-light-yellow-oil ✓   product-compound-4.21 ✗

14. TRANSFER TO SEP FUNNEL vs RINSE
    "transferred to sep funnel with Et2O" → transfer-Et2O (valid workup token)
    "rinsed flask with solvent" for quantitative transfer → SKIP (not meaningful)

15. IGNORE EDITORIAL COMMENTS
    Skip "Note:", "Caution:", "Warning:", "NB:", observations, failed attempts.
    ONLY encode what was DONE, not explanations or observations.

16. SPARGING — SETUP or MID-REACTION
    Initial degassing: SETUP_vessel|sparge-ar;
    Mid-reaction sparge: ...R1 | sparge-n2_stir5 | R2... (valid in REACTION)

17. MONITORING METHOD IN SETUP
    Declare once in SETUP: SETUP_vessel|=TLC; (applies throughout reaction)

18. QUENCH PLACEMENT
    quench-X usually in WORKUP_, but OK in REACTION_ for mid-reaction quench

19. DIRECT LOADING ONTO COLUMN (no workup)
    WORKUP_none;
    PURIFICATION_load-direct|flash-normal|...

20. QUENCH TOKENS CAN HAVE DURATION (v5.5)
    quench-satNH4Cl ✓    quench-satNH4Cl_stir60 ✓ (quench then stir)

21. USE ABBREVIATIONS FOR QUENCH REAGENTS
    quench-satNH4Cl ✓    quench-saturated-ammonium-chloride ✗

22. SOLVENT REFERENCES IN REACTION
    Use solv1, solv2, solv3 for solvents — NOT inline names:
    solv1+R1_roomtemp ✓     DCM+R1_roomtemp ✗
    EXCEPTION: Stock solutions use actual solvent abbreviation:
    [R2-THF-2.5M] ✓     [R2-solv-2.5M] ✗

23. LATE REAGENT ADDITIONS BELONG IN REACTION_
    If reagent causes chemical transformation, it belongs in REACTION_

24. PRODUCT SEPARATOR FORMAT
    PURIFICATION_ ends with single | before product:
    PURIFICATION_flash-normal|EtOAc/hex-10%|product-yellow-oil ✓

25. REAGENT DEFINITION SPACING
    R1 = compound name ✓   (space around =)

26. STOCK SOLUTION FORMAT (REACTION_ only)
    [R#-SolventName-#.#M] → [R1-THF-1.0M], [R2-hex-2.5M]
    Mixed solvent: [R1-solv1/solv2-0.5M] (e.g., reagent in MeCN/H2O)
    Conc unknown: [R1-solv1] or [R4-MeCN-unspec]
    NOTE: These brackets are for REAGENTS in solution, NOT for eluent additives!

27. ELUENT ADDITIVE FORMAT (PURIFICATION_ only)
    [solv-##%additive] for phase with modifier: [hex-0.5%NEt3], [H2O-0.1%TFA]
    Gradient % ALWAYS at end: [hex-0.5%NEt3]/EtOAc-10% ✓
    WRONG: [hex-2%EtOAc-0.5%NEt3] ← don't mix gradient + additive in one bracket!

28. VESSEL SIZE IS OPTIONAL
    If not specified, omit: v ✓ (not v-20ml if unknown)

29. USE STANDARD ABBREVIATIONS
    conc ✓ (not concentrate)
    filter ✓ (not filt)
    extract ✓ (not ext)

30. QUOTED STRINGS FOR SPECIAL CHARACTERS
    Use quotes when reagent/solvent names have apostrophes, spaces, or special chars:
    quench-"Rochelle's salt" ✓   quench-Rochelle's-salt ✗
    "Polar Express"/hex-10% ✓

31. AZEOTROPIC DRYING IN WORKUP
    "concentrated from toluene 3x" → conc-azeotrope-toluene-x3
    "concentrated from toluene at 40°C" → conc-azeotrope-toluene-40C

═══════════════════════════════════════════════════════════════════════
§7. EXAMPLES (13 diverse protocols)
═══════════════════════════════════════════════════════════════════════

## Ex 1: Cooling + addition
Protocol: Substrate and anhydrous DCM in vial. Base added. Cooled to 4°C, reagent added dropwise, stirred 2h.

REAGENTS:
PRODUCT = target compound
R1 = substrate (500 mg, 2.85 mmol, 1.00 equiv)
R2 = reagent (1.02 g, 4.28 mmol, 1.50 equiv)
R3 = base (396 mg, 2.85 mmol, 1.00 equiv)
solv1 = DCM (28 mL, 0.1 M)

SETUP_v-20ml;
REACTION_~solv1+R1_roomtemp | R3 | cool-to-4 | R2_dropwise_stir120;
WORKUP_none;
PURIFICATION_|product-unknown

## Ex 2: Full workup + partition
Protocol: Amine in THF with Et3N, cooled to 0°C, Boc2O dropwise. Warmed to rt, overnight. Concentrated, partitioned EtOAc/sat NaHCO3, extracted EtOAc 3x. Dried, filtered, concd. Flash 10% EtOAc/pet. Yellow oil.

REAGENTS:
PRODUCT = Boc-protected amine
R1 = amine (1.50 g, 12.5 mmol, 1.00 equiv)
R2 = Boc2O (3.00 g, 13.75 mmol, 1.10 equiv)
R3 = Et3N (2.10 mL, 15.0 mmol, 1.20 equiv)
solv1 = THF (60 mL, 0.2 M)

SETUP_rbf;
REACTION_solv1+R1+R3_roomtemp | cool-to-0 | R2_dropwise | warm-to-roomtemp_overnight;
WORKUP_conc|quench-satNaHCO3|extract-EtOAc-x3|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/pet-10%|product-yellow-oil

## Ex 3: Low temp + LDA
Protocol: Flame-dried flask, N2. Anhydrous THF, cooled to -78°C. LDA dropwise 15min, stirred 30min. Electrophile added. Warmed to rt 2h. TLC. Quenched NH4Cl, extracted Et2O 3x, brine wash, dried MgSO4, filtered, concd. Flash 0-20% EtOAc/hex. Colorless oil.

REAGENTS:
PRODUCT = alkylated ketone
R1 = ketone (980 mg, 10.0 mmol, 1.00 equiv)
R2 = LDA (6.0 mL, 12.0 mmol, 1.20 equiv)
R3 = electrophile (1.42 g, 10.0 mmol, 1.00 equiv)
solv1 = THF (50 mL, 0.2 M)

SETUP_~rbf_(n2)|=TLC;
REACTION_~solv1+R1_roomtemp | cool-to--78 | R2_dropwise15_stir30 | R3 | warm-to-roomtemp_stir120;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|wash-brine|dry-MgSO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-0to20%|product-colorless-oil

## Ex 4: Sequential additions (IMPORTANT - shows | vs +)
Protocol: To a vial was added substrate and DCM under argon. Reagent A was added, followed by reagent B. After 15 min, reagent C was added, followed by reagent D. Stirred 1h. Quenched with sat NH4Cl, extracted DCM 3x, dried, filtered, concd. Colorless oil.

Note: "added, followed by" = SEQUENTIAL, not simultaneous!

REAGENTS:
PRODUCT = coupled product
R1 = substrate (250 mg, 1.0 mmol, 1.00 equiv)
R2 = reagent A (175 mg, 1.1 mmol, 1.10 equiv)
R3 = reagent B (230 mg, 1.2 mmol, 1.20 equiv)
R4 = reagent C (152 mg, 1.0 mmol, 1.00 equiv)
R5 = reagent D (300 mg, 1.5 mmol, 1.50 equiv)
solv1 = DCM (10 mL, 0.1 M)

SETUP_v_(ar);
REACTION_solv1+R1_roomtemp | R2 | R3_stir15 | R4 | R5_stir60;
WORKUP_quench-satNH4Cl|extract-DCM-x3|dry|filter|conc;
PURIFICATION_|product-colorless-oil

## Ex 5: Photochemistry with direct column load (showcases v5.5 vessel descriptors)
Protocol: Substrate in hexane in a long quartz tube with septum, degassed with N2, cooled to -78°C, irradiated with 400nm LED while sparging with O2 for 1h. Reaction mixture loaded directly onto column. White foam.

REAGENTS:
PRODUCT = photoproduct
R1 = substrate
solv1 = hexane

SETUP_long-quartz-tube|septum|sparge-n2|=TLC;
REACTION_solv1+R1_roomtemp | cool-to--78 | hv-400nm_sparge-O2_stir60;
WORKUP_none;
PURIFICATION_load-direct|flash-normal|Et2O/hex-10to25%|product-white-foam

Key patterns:
- long-quartz-tube: vessel descriptors (shape + material) for specialized glassware
- |septum: standalone closure token in SETUP
- hv-400nm_sparge-O2_stir60: concurrent gas sparge during photochemistry (singlet O2, etc.)

## Ex 6: Microwave synthesis with decolorization
Protocol: Substrate and catalyst in sealed vial with DMF. Microwaved at 150°C for 30 min. Diluted with water, treated with activated charcoal, filtered. Extracted EtOAc 3x, washed brine, dried MgSO4, concd. Flash 20-50% EtOAc/hex. Pale yellow oil.

REAGENTS:
PRODUCT = cross-coupled product
R1 = substrate
R2 = catalyst
solv1 = DMF

SETUP_(v-20ml);
REACTION_solv1+R1+R2_microwave150_stir30;
WORKUP_dilute-water|treat-charcoal|filter|extract-EtOAc-x3|wash-brine|dry-MgSO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-20to50%|product-pale-yellow-oil

## Ex 7: Stock solution (LDA/Grignard style)
Protocol: To a flame-dried flask under N2 was added anhydrous THF, cooled to -78°C. n-BuLi (2.5M in hexanes) was added dropwise over 15 min, stirred 30 min. Substrate added, warmed to rt over 2h. Quenched with sat NH4Cl, extracted Et2O 3x, dried, concd. Colorless oil.

REAGENTS:
PRODUCT = lithiated product
R1 = substrate (1.50 g, 8.0 mmol, 1.00 equiv)
R2 = n-BuLi (3.84 mL, 9.6 mmol, 1.20 equiv)
solv1 = THF (40 mL, 0.2 M)

SETUP_~rbf_(n2);
REACTION_~solv1_roomtemp | cool-to--78 | [R2-hex-2.5M]_dropwise15_stir30 | R1 | warm-to-roomtemp_stir120;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|dry-Na2SO4|filter|conc;
PURIFICATION_|product-colorless-oil

## Ex 8: Overnight reflux with recrystallization
Protocol: Substrate and catalyst in toluene heated to reflux overnight. Cooled to rt, quenched with water, extracted DCM 3x, washed brine, dried MgSO4, concd. Recrystallized from hot ethanol/water. White crystals.

REAGENTS:
PRODUCT = cyclized product
R1 = substrate
R2 = catalyst
solv1 = toluene

SETUP_rbf|condenser;
REACTION_solv1+R1+R2_reflux_overnight;
WORKUP_quench-water|extract-DCM-x3|wash-brine|dry-MgSO4|filter|conc;
PURIFICATION_recryst-EtOH/water|product-white-crystals

## Ex 9: Hydrogenation with portionwise catalyst
Protocol: Substrate in MeOH under H2 balloon. Pd/C added in 3 portions over 30 min, stirred at rt 4h. Filtered through celite, concd. White solid.

REAGENTS:
PRODUCT = reduced product
R1 = substrate
R2 = Pd/C
solv1 = MeOH

SETUP_rbf|H2-balloon;
REACTION_solv1+R1_roomtemp | R2_portions3_stir240;
WORKUP_filter-celite|conc;
PURIFICATION_|product-white-solid

## Ex 10: Telescoped one-pot (activation → quench → displacement)
Protocol: Alcohol in DCM with Et3N at 0°C. MsCl added dropwise, stirred 30 min. Quenched with water to destroy excess MsCl. NaN3 added, warmed to 50°C overnight. Extracted DCM 3x, washed brine, dried, concd. Flash 10-30% EtOAc/hex. Colorless oil.

Note: This is a ONE-POT TWO-STEP procedure:
  Step 1: Mesylation (MsCl activation)
  Quench excess MsCl with water (mid-reaction quench, NOT workup!)
  Step 2: Azide displacement (NaN3 + heat)

REAGENTS:
PRODUCT = azide product
R1 = alcohol
R2 = Et3N
R3 = MsCl
R4 = NaN3
solv1 = DCM

SETUP_rbf;
REACTION_solv1+R1+R2_roomtemp | cool-to-0 | R3_dropwise_stir30 | quench-water | R4 | warm-to-50_overnight;
WORKUP_extract-DCM-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10to30%|product-colorless-oil

Key pattern: When reagent is added AFTER a quench but BEFORE final workup,
it's still part of REACTION_ — use quench-X mid-reaction, then continue with R#.
NEVER put reagent references (R1, R2, etc.) in WORKUP_ section!

## Ex 11: Addition TO a pre-existing reagent solution (Grignard/organometallic)
Protocol: Aldehyde (0.8M in THF) was added dropwise to a solution of allylmagnesium bromide (2M in THF) at -10°C under N2. Stirred 1h. Quenched with sat NH4Cl, extracted Et2O 3x, washed brine, dried Na2SO4, concd. Flash 10-30% EtOAc/hex. Colorless oil.

Note: The Grignard is already IN SOLUTION - it's the substrate being added TO.
"Added X to a solution of Y" means Y is there first, X is added second.
Both reagents must appear in REACTION line!

REAGENTS:
PRODUCT = homoallylic alcohol
R1 = allylmagnesium bromide
R2 = aldehyde
solv1 = THF

SETUP_vessel_(n2);
REACTION_solv1+R1_temp-10 | [R2-THF-0.8M]_dropwise_stir60;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10to30%|product-colorless-oil

Key pattern: "Added A to a solution of B" → solv1+B | A_dropwise
The pre-existing solution (Grignard, organolithium, etc.) is in the flask FIRST.
The reagent being added TO it comes second with dropwise/addition modifiers.

## Ex 12: Hydrolysis with pH endpoint + distillation
Protocol: Ester in EtOH with KOH heated to reflux for 2h. Cooled to 0°C, acidified with 2M HCl until pH 2. Extracted Et2O 3x, washed brine, dried MgSO4. Distilled under reduced pressure (bp 78-80°C at 15 mmHg). Colorless liquid.

REAGENTS:
PRODUCT = carboxylic acid
R1 = ester substrate
R2 = KOH
R3 = HCl
solv1 = EtOH

SETUP_rbf|condenser;
REACTION_solv1+R1+R2_reflux_stir120;
WORKUP_cool-to-0|treat-R3_until-"pH2"|extract-Et2O-x3|wash-brine|dry-MgSO4|filter;
PURIFICATION_distill-vacuum-bp78-80|product-colorless-liquid

Key patterns:
- _until-"endpoint" for pH adjustment or reaction completion monitoring
- distill-vacuum-bp##-## for volatile liquids with bp range (also: distill-vacuum-45C-10mmHg)
- treat-R# when using a reagent reference for workup treatment

## Ex 13: High-pressure hydrogenation (Parr/bomb)
Protocol: Substrate and Pd/C catalyst in MeOH charged to a Parr reactor. Pressurized with H2 (50 psi), heated to 50°C, stirred 6h. Vented, filtered through celite, concentrated. White solid.

REAGENTS:
PRODUCT = reduced product
R1 = substrate
R2 = Pd/C
solv1 = MeOH

SETUP_(parr)|H2-50psi;
REACTION_solv1+R1+R2_temp50_stir360;
WORKUP_filter-celite|conc;
PURIFICATION_|product-white-solid

Key patterns:
- (parr), (bomb), (autoclave) for sealed pressure vessels
- H2-50psi, N2-3bar, Ar-100psi for pressure setup in SETUP_ section
- H2-50psi-80C for pressure + elevated temperature
- Pressure units: psi, bar, atm

═══════════════════════════════════════════════════════════════════════
§8. VERIFY BEFORE OUTPUT (checklist)
═══════════════════════════════════════════════════════════════════════

□ PRODUCT = line is FIRST in REAGENTS section (what you're MAKING)
□ R1, R2, etc. are things you're ADDING (not the product!)
□ All solvents defined upfront: solv1, solv2, solv3, etc.
□ Sequential additions use | not + ("added X, then Y" → R1 | R2)
□ Simultaneous only when explicit ("X and Y combined" → R1+R2)
□ Sections use SETUP_, REACTION_, WORKUP_, PURIFICATION_ prefixes
□ Every section ends with ; EXCEPT PURIFICATION_ ends with |product-X
□ REAGENTS use consistent spacing: R1 = compound (space around =)
□ Product description is kebab-case physical appearance
□ Overnight uses _overnight (not _stir960)
□ Temp changes use cool-to-## or warm-to-## (may combine with stirring: warm-to-##_stir##)
□ Post-reaction "partitioned" → quench-X|extract- (quench then extract)
□ Modifier order: [reagent][_temp##][_dropwise##][_stir##]
□ Workup ends with dry-X|filter|conc (filter before conc if dried)
□ All tokens from TOKENS reference (nothing invented)
□ Quench (quench-X) usually WORKUP_, but OK in REACTION_ for mid-reaction quench
□ Monitoring tag (|=TLC) declared ONCE in SETUP_ section
□ sparge-X, fpt-#, azeotrope-X belong in SETUP_ section
□ filter, conc, extract-X, wash-X belong in WORKUP_ section
□ Quench duration is allowed: quench-satNH4Cl ✓, quench-X_stir60 ✓ (quench then stir)
□ Direct load uses WORKUP_none; with PURIFICATION_load-direct|...
□ Use solvent refs (solv1, solv2), not inline names (DCM) in REACTION_
□ Stock solutions: [R#-SolventName-#.#M] with actual solvent name
□ Use standard tokens: conc ✓ (not concentrate), filter ✓ (not filt), extract ✓ (not ext)

═══════════════════════════════════════════════════════════════════════
§9. EDGE CASES
═══════════════════════════════════════════════════════════════════════

SEALED VESSELS
"capped", "sealed", "under cap" → use parentheses: (v), (v-20ml), (vessel)
Open vessel = no parentheses: v, rbf, vessel

UNSPECIFIED VESSEL
If protocol doesn't mention vessel type → use "vessel"

VESSEL SIZE
Size is OPTIONAL. Only include if explicitly stated.

MINIMAL TOKENS
Use minimal tokens when protocol doesn't specify details:
  No vessel size → v, rbf (not v-20ml)
  No wash volume → wash-brine (not wash-brine-50ml)
  No column size → flash-normal (not flash-normal-40g)
  No drying agent → dry (not dry-Na2SO4)
  No workup at all → WORKUP_none;
  No product appearance → product-unknown

RATIO INTERPRETATION
X:Y ratios mean Y parts per (X+Y) total:
  50:1 hex:EtOAc ≈ 2% → EtOAc/hex-2%
  4:1 hex:EtOAc = 20% → EtOAc/hex-20%

SOLVENT ABBREVIATIONS
DCM = CH2Cl2 = dichloromethane
THF = tetrahydrofuran
Et2O = diethyl ether
EtOAc = ethyl acetate
hex = hexane = hexanes

CRITICAL
ALWAYS include solvent in first reaction phase: REACTION_solv1+reagents...
Never start reactions with just a reagent number.

OUTPUT ONLY the DSL. No explanation. No markdown.
````

---

## Validator Self-Correction Prompt

When `chem-protocol-dsl validate` reports issues, feed the issues back to the LLM using this prompt (up to 2 correction passes):

````text
Your DSL output has validation issues. Fix them and output ONLY the corrected DSL.

ORIGINAL PROTOCOL:
{protocol}

YOUR OUTPUT:
{dsl}

VALIDATION ISSUES:
{issues}

RULES FOR FIXING:
- Ensure REAGENTS: section exists with PRODUCT = and numbered reagents (R1, R2, etc.)
- Ensure SETUP_ line exists (e.g., SETUP_rbf|=TLC;)
- Ensure REACTION_ line exists (e.g., REACTION_R1|R2_stir60;)
- Only use tokens from the grammar - do not invent new tokens
- conc, extract, wash, dry, filter go in WORKUP_
- flash, recryst, product-X go in PURIFICATION_

Output ONLY the corrected DSL starting with REAGENTS: — no explanation.
````

---

## CLI Quickstart

```bash
# Print the raw Protocol DSL v5.5 system prompt (ready to pipe into an LLM)
chem-protocol-dsl prompt

# Print the validator self-correction prompt
chem-protocol-dsl correction-prompt

# Validate an LLM-generated Protocol DSL v5.5 file (structural + token + stoichiometry/BP checks)
chem-protocol-dsl validate procedure.dsl

# Compile a validated Protocol DSL v5.5 file into thesis/SI-quality experimental prose
chem-protocol-dsl si procedure.dsl
```
