# Diagrams

One diagram of each type that Nagira draws, and a large flowchart at the end.

## Flowchart

```mermaid
flowchart TD
  open[Open a file] --> read{Can it be read?}
  read -->|yes| show[Show the page]
  read -.->|no| why[Say why]
  subgraph page [On the page]
    show --> edit([Edit])
    edit ==> save[(Save)]
  end
  why --> open
```

## Sequence

```mermaid
sequenceDiagram
  autonumber
  participant User
  participant Window
  participant Worker
  participant Disk
  User->>Window: Open notes.md
  Window->>+Worker: Read it
  Worker->>Disk: Bytes, please
  Disk-->>Worker: 12 KB
  Worker-->>-Window: The page
  alt The file changes
    Disk->>Window: It is newer
    Note over Window,Worker: The same way again
  else Nothing happens
    Window->>Window: Stay still
  end
```

## Class

```mermaid
classDiagram
  class Shape {
    <<interface>>
    +area() float
  }
  class Circle {
    -float radius
    +area() float
  }
  class Square {
    -float side
    +area() float
  }
  Shape <|.. Circle
  Shape <|.. Square
  Drawing "1" *-- "many" Shape : holds
```

## State

```mermaid
stateDiagram-v2
  [*] --> Clean
  Clean --> Changed : type
  Changed --> Saving : Ctrl+S
  Saving --> Clean : done
  Saving --> Changed : failed
  Clean --> [*]
```

## Entity relationship

```mermaid
erDiagram
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE : contains
  PRODUCT ||--o{ LINE : "is in"
  CUSTOMER {
    int id PK
    string name
  }
  ORDER {
    int id PK
    int customer FK
    date placed
  }
```

## Gantt

```mermaid
gantt
  title A small project
  dateFormat YYYY-MM-DD
  section Design
  Sketch       :done, a1, 2026-01-05, 5d
  Review       :active, a2, after a1, 3d
  section Build
  First part   :b1, after a2, 8d
  Second part  :b2, after b1, 6d
  Release      :milestone, after b2, 0d
```

## Pie

```mermaid
pie title Lines of code
  "Rust" : 82
  "Tests" : 14
  "Scripts" : 4
```

## Mindmap

```mermaid
mindmap
  root((Garden))
    Vegetables
      Tomatoes
      Beans
    Flowers
      Roses
      Tulips
    Tools
      Spade
```

## Timeline

```mermaid
timeline
  title Writing
  3200 BC : Clay tablets
  105 : Paper in China
  1450 : Printing press
  1868 : Typewriter
  2004 : Markdown
```

## User journey

```mermaid
journey
  title A day of writing
  section Morning
    Make tea: 5: Ann
    Read the notes: 4: Ann, Bob
  section Afternoon
    Write: 3: Ann
    Correct: 2: Bob
```

## Git graph

```mermaid
gitGraph
  commit id: "start"
  branch feature
  commit id: "draft"
  commit id: "tests"
  checkout main
  commit id: "fix"
  merge feature tag: "v1.0"
  commit id: "docs"
```

## Quadrant

```mermaid
quadrantChart
  title What to do first
  x-axis Little work --> Much work
  y-axis Little use --> Much use
  quadrant-1 Plan
  quadrant-2 Do now
  quadrant-3 Leave
  quadrant-4 Avoid
  Search: [0.4, 0.8]
  Spelling: [0.7, 0.7]
  Colors: [0.2, 0.3]
```

## XY chart

```mermaid
xychart-beta
  title "Rain in a year"
  x-axis [jan, feb, mar, apr, may, jun, jul, aug, sep, oct, nov, dec]
  y-axis "Rain in mm" 0 --> 100
  bar [48, 41, 47, 52, 68, 74, 66, 58, 51, 46, 53, 55]
  line [48, 41, 47, 52, 68, 74, 66, 58, 51, 46, 53, 55]
```

## Sankey

```mermaid
sankey-beta
Sun,Electricity,30
Wind,Electricity,45
Electricity,Homes,40
Electricity,Factories,25
Electricity,Lost,10
```

## Block

```mermaid
block-beta
  columns 3
  input["Input"] parse["Parse"] page["Page"]
  bytes["The bytes of the file"]:3
  input --> parse
  parse --> page
```

## Requirement

```mermaid
requirementDiagram
  requirement fidelity {
    id: 1
    text: Bytes stay as they are
    risk: high
    verifymethod: test
  }
  element corpus {
    type: files
  }
  corpus - verifies -> fidelity
```

## C4

```mermaid
C4Context
  title Who uses what
  Person(writer, "Writer", "Keeps notes")
  System(editor, "Editor", "Shows and edits them")
  System_Ext(disk, "File system", "Holds the files")
  Rel(writer, editor, "Writes with")
  Rel(editor, disk, "Reads and saves")
```

## A large flowchart

It has 150 nodes and 240 links.

```mermaid
flowchart TD
  n1[Step 1]
  n2[Step 2]
  n3[Step 3]
  n4[Step 4]
  n5[Step 5]
  n6[Step 6]
  n7[Step 7]
  n8[Step 8]
  n9[Step 9]
  n10[Step 10]
  n11[Step 11]
  n12[Step 12]
  n13[Step 13]
  n14[Step 14]
  n15[Step 15]
  n16[Step 16]
  n17[Step 17]
  n18[Step 18]
  n19[Step 19]
  n20[Step 20]
  n21[Step 21]
  n22[Step 22]
  n23[Step 23]
  n24[Step 24]
  n25[Step 25]
  n26[Step 26]
  n27[Step 27]
  n28[Step 28]
  n29[Step 29]
  n30[Step 30]
  n31[Step 31]
  n32[Step 32]
  n33[Step 33]
  n34[Step 34]
  n35[Step 35]
  n36[Step 36]
  n37[Step 37]
  n38[Step 38]
  n39[Step 39]
  n40[Step 40]
  n41[Step 41]
  n42[Step 42]
  n43[Step 43]
  n44[Step 44]
  n45[Step 45]
  n46[Step 46]
  n47[Step 47]
  n48[Step 48]
  n49[Step 49]
  n50[Step 50]
  n51[Step 51]
  n52[Step 52]
  n53[Step 53]
  n54[Step 54]
  n55[Step 55]
  n56[Step 56]
  n57[Step 57]
  n58[Step 58]
  n59[Step 59]
  n60[Step 60]
  n61[Step 61]
  n62[Step 62]
  n63[Step 63]
  n64[Step 64]
  n65[Step 65]
  n66[Step 66]
  n67[Step 67]
  n68[Step 68]
  n69[Step 69]
  n70[Step 70]
  n71[Step 71]
  n72[Step 72]
  n73[Step 73]
  n74[Step 74]
  n75[Step 75]
  n76[Step 76]
  n77[Step 77]
  n78[Step 78]
  n79[Step 79]
  n80[Step 80]
  n81[Step 81]
  n82[Step 82]
  n83[Step 83]
  n84[Step 84]
  n85[Step 85]
  n86[Step 86]
  n87[Step 87]
  n88[Step 88]
  n89[Step 89]
  n90[Step 90]
  n91[Step 91]
  n92[Step 92]
  n93[Step 93]
  n94[Step 94]
  n95[Step 95]
  n96[Step 96]
  n97[Step 97]
  n98[Step 98]
  n99[Step 99]
  n100[Step 100]
  n101[Step 101]
  n102[Step 102]
  n103[Step 103]
  n104[Step 104]
  n105[Step 105]
  n106[Step 106]
  n107[Step 107]
  n108[Step 108]
  n109[Step 109]
  n110[Step 110]
  n111[Step 111]
  n112[Step 112]
  n113[Step 113]
  n114[Step 114]
  n115[Step 115]
  n116[Step 116]
  n117[Step 117]
  n118[Step 118]
  n119[Step 119]
  n120[Step 120]
  n121[Step 121]
  n122[Step 122]
  n123[Step 123]
  n124[Step 124]
  n125[Step 125]
  n126[Step 126]
  n127[Step 127]
  n128[Step 128]
  n129[Step 129]
  n130[Step 130]
  n131[Step 131]
  n132[Step 132]
  n133[Step 133]
  n134[Step 134]
  n135[Step 135]
  n136[Step 136]
  n137[Step 137]
  n138[Step 138]
  n139[Step 139]
  n140[Step 140]
  n141[Step 141]
  n142[Step 142]
  n143[Step 143]
  n144[Step 144]
  n145[Step 145]
  n146[Step 146]
  n147[Step 147]
  n148[Step 148]
  n149[Step 149]
  n150[Step 150]
  n1 --> n2
  n1 --> n3
  n2 --> n4
  n2 --> n5
  n3 --> n6
  n3 --> n7
  n4 --> n8
  n4 --> n9
  n5 --> n10
  n5 --> n11
  n6 --> n12
  n6 --> n13
  n7 --> n14
  n7 --> n15
  n8 --> n16
  n8 --> n17
  n9 --> n18
  n9 --> n19
  n10 --> n20
  n10 --> n21
  n11 --> n22
  n11 --> n23
  n12 --> n24
  n12 --> n25
  n13 --> n26
  n13 --> n27
  n14 --> n28
  n14 --> n29
  n15 --> n30
  n15 --> n31
  n16 --> n32
  n16 --> n33
  n17 --> n34
  n17 --> n35
  n18 --> n36
  n18 --> n37
  n19 --> n38
  n19 --> n39
  n20 --> n40
  n20 --> n41
  n21 --> n42
  n21 --> n43
  n22 --> n44
  n22 --> n45
  n23 --> n46
  n23 --> n47
  n24 --> n48
  n24 --> n49
  n25 --> n50
  n25 --> n51
  n26 --> n52
  n26 --> n53
  n27 --> n54
  n27 --> n55
  n28 --> n56
  n28 --> n57
  n29 --> n58
  n29 --> n59
  n30 --> n60
  n30 --> n61
  n31 --> n62
  n31 --> n63
  n32 --> n64
  n32 --> n65
  n33 --> n66
  n33 --> n67
  n34 --> n68
  n34 --> n69
  n35 --> n70
  n35 --> n71
  n36 --> n72
  n36 --> n73
  n37 --> n74
  n37 --> n75
  n38 --> n76
  n38 --> n77
  n39 --> n78
  n39 --> n79
  n40 --> n80
  n40 --> n81
  n41 --> n82
  n41 --> n83
  n42 --> n84
  n42 --> n85
  n43 --> n86
  n43 --> n87
  n44 --> n88
  n44 --> n89
  n45 --> n90
  n45 --> n91
  n46 --> n92
  n46 --> n93
  n47 --> n94
  n47 --> n95
  n48 --> n96
  n48 --> n97
  n49 --> n98
  n49 --> n99
  n50 --> n100
  n50 --> n101
  n51 --> n102
  n51 --> n103
  n52 --> n104
  n52 --> n105
  n53 --> n106
  n53 --> n107
  n54 --> n108
  n54 --> n109
  n55 --> n110
  n55 --> n111
  n56 --> n112
  n56 --> n113
  n57 --> n114
  n57 --> n115
  n58 --> n116
  n58 --> n117
  n59 --> n118
  n59 --> n119
  n60 --> n120
  n60 --> n121
  n61 --> n122
  n61 --> n123
  n62 --> n124
  n62 --> n125
  n63 --> n126
  n63 --> n127
  n64 --> n128
  n64 --> n129
  n65 --> n130
  n65 --> n131
  n66 --> n132
  n66 --> n133
  n67 --> n134
  n67 --> n135
  n68 --> n136
  n68 --> n137
  n69 --> n138
  n69 --> n139
  n70 --> n140
  n70 --> n141
  n71 --> n142
  n71 --> n143
  n72 --> n144
  n72 --> n145
  n73 --> n146
  n73 --> n147
  n74 --> n148
  n74 --> n149
  n75 --> n150
  n1 --> n5
  n2 --> n7
  n3 --> n9
  n4 --> n11
  n5 --> n13
  n6 --> n15
  n7 --> n17
  n8 --> n19
  n9 --> n21
  n10 --> n23
  n11 --> n25
  n12 --> n27
  n13 --> n29
  n14 --> n31
  n15 --> n33
  n16 --> n35
  n17 --> n37
  n18 --> n39
  n19 --> n41
  n20 --> n43
  n21 --> n45
  n22 --> n47
  n23 --> n49
  n24 --> n51
  n25 --> n53
  n26 --> n55
  n27 --> n57
  n28 --> n59
  n29 --> n61
  n30 --> n63
  n31 --> n65
  n32 --> n67
  n33 --> n69
  n34 --> n71
  n35 --> n73
  n36 --> n75
  n37 --> n77
  n38 --> n79
  n39 --> n81
  n40 --> n83
  n41 --> n85
  n42 --> n87
  n43 --> n89
  n44 --> n91
  n45 --> n93
  n46 --> n95
  n47 --> n97
  n48 --> n99
  n49 --> n101
  n50 --> n103
  n51 --> n105
  n52 --> n107
  n53 --> n109
  n54 --> n111
  n55 --> n113
  n56 --> n115
  n57 --> n117
  n58 --> n119
  n59 --> n121
  n60 --> n123
  n61 --> n125
  n62 --> n127
  n63 --> n129
  n64 --> n131
  n65 --> n133
  n66 --> n135
  n67 --> n137
  n68 --> n139
  n69 --> n141
  n70 --> n143
  n71 --> n145
  n72 --> n147
  n73 --> n149
  n74 --> n104
  n75 --> n105
  n76 --> n106
  n77 --> n107
  n78 --> n108
  n79 --> n109
  n80 --> n110
  n81 --> n111
  n82 --> n112
  n83 --> n113
  n84 --> n114
  n85 --> n115
  n86 --> n116
  n87 --> n117
  n88 --> n118
  n89 --> n119
  n90 --> n120
  n91 --> n121
```

The end.
