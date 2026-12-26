# Usual flowcharts

Flowcharts as they are found in documents, for tests of the reader and of Edit mode.

```mermaid
flowchart TD
    A[Christmas] -->|Get money| B(Go shopping)
    B --> C{Let me think}
    C -->|One| D[Laptop]
    C -->|Two| E[iPhone]
    C -->|Three| F[fa:fa-car Car]
```

```mermaid
graph TD;
    A-->B;
    A-->C;
    B-->D;
    C-->D;
```

```mermaid
flowchart LR
    id1[(Database)]
```

```mermaid
flowchart LR
    id
```

```mermaid
flowchart LR
    A-- This is the text! ---B
```

```mermaid
flowchart LR
    A---|This is the text|B
```

```mermaid
flowchart LR
   A-.->B;
```

```mermaid
flowchart LR
   A == text ==> B
```

```mermaid
flowchart LR
   A -- text --> B -- text2 --> C
```

```mermaid
flowchart LR
   a --> b & c--> d
```

```mermaid
flowchart TB
    A & B--> C & D
```

```mermaid
flowchart LR
    A o--o B
    B <--> C
    C x--x D
```

```mermaid
flowchart TD
    A[Start] --> B{Is it?}
    B -->|Yes| C[OK]
    C --> D[Rethink]
    D --> B
    B ---->|No| E[End]
```

```mermaid
flowchart LR
    id1["This is the (text) in the box"]
```

```mermaid
flowchart LR
    A["A double quote:#quot;"] --> B["A dec char:#9829;"]
```

```mermaid
flowchart TB
    c1-->a2
    subgraph one
    a1-->a2
    end
    subgraph two
    b1-->b2
    end
    subgraph three
    c1-->c2
    end
    one --> two
    three --> two
    two --> c2
```

```mermaid
flowchart LR
  subgraph TOP
    direction TB
    subgraph B1
        direction RL
        i1 -->f1
    end
    subgraph B2
        direction BT
        i2 -->f2
    end
  end
  A --> TOP --> B
  B1 --> B2
```

```mermaid
%%{init: {"flowchart": {"htmlLabels": false}} }%%
flowchart LR
subgraph "One"
  a("`The **cat**
  in the hat`") -- "edge label" --> b{{"`The **dog** in the hog`"}}
end
subgraph "`**Two**`"
  c("`The **cat**
  in the hat`") -- "`Bold **edge label**`" --> d("The dog in the hog")
end
```

```mermaid
flowchart LR
    A-->B
    B-->C
    C-->D
    click A callback "Tooltip for a callback"
    click B "https://www.github.com" "This is a tooltip for a link"
    click C call callback() "Tooltip for a callback"
    click D href "https://www.github.com" "This is a tooltip for a link"
```

```mermaid
flowchart LR
%% this is a comment A -- text --> B{node}
   A -- text --> B -- text2 --> C
```

```mermaid
flowchart LR
    id1(Start)-->id2(Stop)
    style id1 fill:#f9f,stroke:#333,stroke-width:4px
    style id2 fill:#bbf,stroke:#f66,stroke-width:2px,color:#fff,stroke-dasharray: 5 5
```

```mermaid
flowchart LR
    A:::someclass --> B
    classDef someclass fill:#f96
```

```mermaid
flowchart TD
    B["fab:fa-twitter for peace"]
    B-->C[fa:fa-ban forbidden]
    B-->D(fa:fa-spinner)
    B-->E(A fa:fa-camera-retro perhaps?)
```

```mermaid
graph LR
    A[Square Rect] -- Link text --> B((Circle))
    A --> C(Round Rect)
    B --> D{Rhombus}
    C --> D
```

```mermaid
flowchart TB
    sq[Square shape] --> ci((Circle shape))
    subgraph A
        od>Odd shape]-- Two line<br/>edge comment --> ro
        di{Diamond with <br/> line break} -.-> ro(Rounded<br>square<br>shape)
        di==>ro2(Rounded square shape)
    end
    %% Notice that no text in shape are added here instead that is appended further down
    e --> od3>Really long text with linebreak<br>in an Odd shape]
    %% Comments after double percent signs
    e((Inner / circle<br>and some odd <br>special characters)) --> f(,.?!+-*ز)
    cyr[Cyrillic]-->cyr2((Circle shape Начало));
     classDef green fill:#9f6,stroke:#333,stroke-width:2px;
     classDef orange fill:#f96,stroke:#333,stroke-width:4px;
     class sq,e green
     class di orange
```

```mermaid
---
title: Node with text
---
flowchart LR
    id1[This is the text in the box]
```

```mermaid
flowchart LR
  A e1@==> B
  e1@{ animate: true }
```

```mermaid
flowchart RL
    A@{ shape: manual-file, label: "File Handling"}
    B@{ shape: manual-input, label: "User Input"}
    C@{ shape: docs, label: "Multiple Documents"}
    A --> B --> C
```

```mermaid
graph TB
    subgraph Client
        browser[Browser]
        mobile[Mobile app]
    end
    subgraph Server ["Server side"]
        api[API gateway]
        auth[Auth service]
        api --> auth
    end
    db[(PostgreSQL)]
    cache[(Redis)]
    browser --> api
    mobile --> api
    auth --> db
    api --> cache
    api -.->|async| queue[[Queue]]
    queue --> worker[Worker]
    worker --> db
```

```mermaid
flowchart LR
    dev([Developer]) -->|git push| repo[GitHub]
    repo --> ci{CI passes?}
    ci -->|yes| build[Build image]
    ci -->|no| dev
    build --> reg[(Registry)]
    reg --> k8s[Deploy to Kubernetes]
    k8s --> mon[Monitoring]
    mon -. alert .-> dev
    linkStyle 3 stroke:#f00,stroke-width:2px
    linkStyle default stroke:#888
```

```mermaid
graph TD
    Start([Start]) --> Input[/Read input/]
    Input --> Check{Valid?}
    Check -- No --> Err[Show error]
    Err --> Input
    Check -- Yes --> Work[Process]
    Work --> Out[\Write output\]
    Out --> Stop([Stop])
```

```mermaid
flowchart TD
    A[Hard edge] -->|Link text| B(Round edge)
    B --> C{Decision}
    C -->|One| D[Result one]
    C -->|Two| E[Result two]
```

```mermaid
flowchart TD
    S1[Step 1: collect] --> S2[Step 2: clean]
    S2 --> S3[Step 3: analyse]
    S3 --> S4{Enough data?}
    S4 -->|"no (retry)"| S1
    S4 -->|yes| S5[Report]
```

```mermaid
graph LR
A[main.rs] --> B[lib.rs]
B --> C[parser/mod.rs]
B --> D[render/mod.rs]
C --> E[lexer.rs]
D --> F{{gpu}}
```

```mermaid
flowchart TD
    subgraph sub1 [First]
        a --> b
    end
    subgraph sub2 [Second]
        c --> d
    end
    sub1 --> sub2
    b --> c
```

```mermaid
flowchart TD
    A[Start]:::ok --> B[Next]:::warn
    B --> C{Done?}
    C -- yes --> D[End]
    C -- no --> A
    classDef ok fill:#cfc,stroke:#393
    classDef warn fill:#ffc,stroke:#993
```

```mermaid
flowchart TD
    A[Order placed] --> B[Check stock] --> C{In stock?}
    C -->|Yes| D[Pack] --> E[Ship] --> F((Done))
    C -->|No| G[Order more] --> B
```

```mermaid
graph TD
    accTitle: My title
    accDescr: My description
    A --> B
```

```mermaid
flowchart LR
    A[Text with "quotes" inside] --> B
```

```mermaid
flowchart TD
    A --> B %% trailing comment
    B --> C
```

```mermaid
flowchart TD
    A[Web.Server] --> B[API / v2]
    B --> C[user@example.com]
    B --> D[50% off & more]
```

```mermaid
flowchart TD
    node.one --> node.two
    A/B --> C
```

```mermaid
flowchart TD
  1[One] --> 2[Two]
  2 --> 3[Three]
```
