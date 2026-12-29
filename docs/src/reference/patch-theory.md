# Patch Theory

*A background page: it describes no command and changes none. The literature as read in December 2026; prikk as the 0.72.0 release, on whose published build every command here was run. What it says of other projects is our reading of the sources in section 9; their authors have not reviewed it. If something is wrong or unfair to a work it describes, please [open an issue](https://github.com/prikk-vcs/prikk/issues).*

The commands and outcomes it names are described where they live: [Patch Algebra](patch-algebra.md), [Merging](../guide/merge.md), [Commands: Merge](commands/merge.md#merge-evidence) and [Data Model](data-model.md).

## 1. Purpose, method and thanks

This page asks two questions. What mathematical foundations have been proposed for merging changes in version control, and how far has each been established? And where does prikk stand among them?

It owes its first half to the people whose work it describes. Darcs made patches the subject of a theory, one that its author says began in email discussions with Tom Lord. Pijul showed that a system can keep a change unchanged and still merge it. The categorical, homotopical and program-logic papers gave the field precise words. The replicated-data community produced the most complete machine-checked results this survey found. prikk is small and young, and it stands on this work. Where the page says that something is not yet proven, it reports what the authors say or what a search did not find; that is no judgement of the work, and open problems that a project documents openly are to its credit.

**How it was made.** The literature half was compiled from papers, manuals, release notes and source code, each cited in section 9; each statement about another work was compared with its source. Where a statement rests only on an abstract, a secondary source or one search pass, it says so. No proof was checked: "proved" means that the cited authors state and prove it. The prikk half was read from the source of the 0.72.0 release and run on its published build: "measured" means a command was run, "read" means it comes from the source only. Section 8 lists the limits of the survey.

## 2. Summary

- Several lines of mathematics bear on merging (section 3). Trace theory and confluence lie under all of them. Three-way merge on snapshots is the widely used counterpart.
- To the knowledge of this survey, none of these lines yet offers a complete, proven foundation for a full version control system with conflicts, files and renames. The machine-checked results so far are mostly for designs in which an operation is applied as it was made and is not transformed against others.
- prikk implements none of these theories. It is a set of immutable, author-signed patches. A merge is the union of two such sets, and prikk allows it only when replaying the two sides in both orders gives the same state; otherwise it refuses and writes nothing. It merges at the granularity of the file. That follows from its signing model and keeps it on the side of the field where most of the machine-checked results lie. Its nearest published vocabulary is the program-logic reading of patches together with trace theory.
- What prikk lacks is a short written statement of the small theory it relies on. Whether a verifier should judge a merge again is an open choice ([what a merge block asserts](../guide/merge.md#what-gets-recorded)). Merging two edits of one file is a larger design choice that the literature does not yet settle for a signed system.

## 3. The lines of work

### 3.1 Darcs: patches that commute

**The idea.** Darcs treats a repository as a set of patches, each living between two contexts. Its primitives are an inverse (required of primitive patches; the darcs-3 conflictor has none) and a partial *commute* that turns the sequence AB into B′A′ with the same overall effect, or fails [1][6]. For primitive patches the clean merge is derived from these two: to merge parallel patches A and B that do not conflict, commute the inverse of A past B; if that commute fails, the two conflict [1][6].

The laws are that inverse is an involution, that commute is unique and its own inverse, a "square" law relating a commute to the commute of an inverse, and *permutivity*: reordering several patches gives a result that does not depend on which pairwise swaps were used [1][2][3][6]. Darcs holds that a commute changes how a patch is written and not the patch, which describes the same change in another context; the founding text grants that "the same change" is not itself defined [1].

**What it established.** That a version control system can be built on an algebra of changes and not on snapshots, with cherry-picking and reordering as first-class operations. Every later patch-based design, prikk included, starts there.

**Formal status.** The conflict-free core has paper proofs that start from the laws as axioms [2][3], and a Haskell type-level check that contexts match [4]. The founding text is candid that its own arguments are informal and that its author did not know how to prove that the two founding requirements on merge can be satisfied together, while believing that they can [1].

For conflicts, the main proof-assistant effort is Lynagh's Camp, in Coq. For a simple model of a hunk patch, with a few axioms, the commute laws and the consistency of commuting within a sequence of patches without conflicts are machine-checked, though not yet in the general form its author wanted [5]. Its last compiled draft (January 2012) states the properties of merge and of commuting conflictors as conjectures or as lemmas with unfinished proofs, and its public sources, last changed in March 2014, still do [5]. This survey did not find a complete machine-checked proof of a commutation theory that includes conflicts.

**Conflicts.** Each Darcs format represents a conflict as a special patch that cancels the conflicting changes and remembers them: nested "mergers" in darcs-1, "conflictors" in darcs-2, and Camp-style conflictors in darcs-3 [1][6]. The well-known exponential merge time belongs to nested conflicts in darcs-1 and to recursive conflicts in darcs-2. The Darcs 2.16 release notes, which introduce darcs-3 as a preview, report the worst case reduced from exponential to quadratic, with a test generator over all conflict scenarios among their reasons; the source also carries short proofs, written as comments, that particular cases cannot arise or must succeed [6].

Darcs documents its own open points: its tests note that commute symmetry and the merge-commute law fail on some darcs-2 patches with duplicates, and `darcs init` describes darcs-3 as experimental, with an on-disk format not yet final [6].

**Identical changes.** Whether an identical change made independently on both sides conflicts depends on the format: it does in darcs-1 and in darcs-3, and it does not in darcs-2, where the second copy becomes a "duplicate" with no effect. Darcs's documentation traces this device to reports from darcs-1 users that it would be better, while noting (in 2012) that the reason was not certain. Darcs's own test of the case expects exactly this [6].

**Identity.** Darcs identifies a named patch by a hash of its metadata (name, author, date, log), which stays the same under commute and, as the source notes, does not guarantee the patch's contents [6]. Signing covers a bundle in transit (`send` can sign it, `apply` can require a signature); this survey found no signature stored in the repository [6].

### 3.2 The categorical theory: a merge is a pushout

**The idea.** Mimram and Di Giusto model one text file [7]. Objects are finite sequences of lines, and a patch is an order-preserving partial injection saying which lines are kept. A merge of two patches from the same file is a *pushout*: the smallest file that both results map into compatibly. A conflict is exactly a pair of patches with no pushout. The authors then add the missing pushouts in the most general way (the free conservative finite cocompletion) and compute what the new objects are: finite sets of labelled lines with a transitive relation, which may contain cycles. A conflicted file is thus an ordinary object, in which two lines may simply be unordered.

**What it established.** A definition of merge and of conflict that does not depend on any algorithm, and the insight that conflicted states can be legitimate states. This is the clearest statement of what a merge *should* be.

**Formal status.** The proofs are on paper, in a refereed paper. It proves the description of the completed category for patches that only insert lines (Theorem 15), and states the generalisation to patches that also delete as Theorem 20, proved in an appendix by adapting each step [7].

The deletion case has been questioned informally: a 2017 blog post by Joe Neeman says that with deletions the completed category is not closed under pushouts, and Pierre-Étienne Meunier of Pijul wrote in a 2019 forum thread that the paper is wrong on this point and that there is no canonical extension to line deletions [9]. Neeman shows an example and leaves the argument as an exercise; Meunier gives no argument. This survey found no erratum, no peer-reviewed discussion and no reply from the authors; it has checked neither the proof nor the objections, and takes no position. The authors leave to future work several files, moves, structured data, repositories and branches, inverses and algorithms [7].

### 3.3 Pijul: the idea built as a graph that only grows

**The idea.** Pijul keeps the view that a merge is a pushout [9][10] and that a conflicted state is a state [8]. Its documented model is a labelled graph. Vertices are intervals of bytes, each named by the hash of the change that introduced it and a position in that change. Edges are alive or dead. A change either adds vertices in a context or relabels edges; deleting text marks it dead and removes nothing. Files and directories are in the same graph, each as a name vertex and a separate vertex for the file itself, which, the manual says, lets directory renames commute with file renames, and file renames with edits at the beginning of the file [8].

**Conflicts.** A conflict is always between changes, and it shows as a property of the graph (for example alive vertices with no path between them, or content that is both alive and dead), not as a failure to apply. Changes can be applied to a conflicted repository, and a resolution is itself a change [8].

**What it established.** That changes can be stored once, identified by a hash, and applied unchanged wherever their dependencies are present: "Pulled changes do not change when imported" [8]. Among version control systems this is the design closest to prikk in the property that matters most to prikk.

**Formal status.** The project describes Pijul as based on a sound mathematical theory of changes, and its manual states that the model is a conflict-free replicated data type and gives a short argument [8]. This survey did not find the proofs published or machine-checked; the project's January 2022 announcement describes testing at scale on imported Git repositories and hand-inspected pathological cases [10].

In 2019, of the implementation of that time, Meunier wrote that its category is cocomplete and that its merges are pushouts, but that it is not constructed as a free cocompletion [9]. On that account the paper's description of the free cocompletion is not a statement about Pijul's category; this is the survey's reading. Meunier's 2024 talk presents the rewrite for 1.0 as states in directed graphs [10]; the survey found no statement on whether that category is a free cocompletion. Pijul 1.0 has been in beta from January 2022; the newest release found is 1.0.0-beta.26 (October 2026) [10].

### 3.4 Homotopical patch theory

Angiuli, Morehouse, Licata and Harper describe a patch theory as a higher inductive type: patch contexts (classes of repository states) are points, patches are paths, and patch laws are paths between paths [11]. It is an elegant account of what "laws of patches" means, worked out for small example languages (an integer, a fixed-length document, counters, one text file). The authors name two difficulties: every patch must have a two-sided inverse, which patches typically lack; and functions such as merge, defined by cases on paths, need induction principles that must first be proved. A merge is required to reconcile the two sides and to be symmetric; undoing both sides always qualifies, and the authors note that this can be used to signal a conflict. Patches that the laws equate are the same patch, which this survey reads as: a patch has no identity beyond the laws.

The authors present the work as a programming application of homotopy type theory; this survey found no version control system built on it. Two of its proofs are machine-checked by the authors in Agda; they say that its programs could not yet be run. A 2022 master's thesis by Kløvstad implements three of its patch theories in Cubical Agda, with some of their patch laws left out, as the thesis says [11].

### 3.5 Program logic: patches as Hoare triples

Swierstra and Löh read a history as a program and a patch as a Hoare triple {P} c {Q} [12]. A conflict on applying a patch has a definition that needs no merge algorithm: applying a patch to a repository that does not meet its precondition. Two patches are *independent* when the part of the repository each one changes is disjoint from what the other mentions, and the frame rule of separation logic then gives, by a derivation on paper, that independent patches can be applied in either order with the same result.

The authors report a Coq model in which the semantics and the frame rule are proven sound for two of their systems: several binary files, and the lines of one text file. The paper presents its systems (binary files with rename, one text file, directories) separately and does not combine them. The authors say that it does not model a realistic system, though they see no obvious technical obstacle to one, and that independence is sufficient for merging patches to exist, not necessary: when two branches conflict in a merge depends, they say, on the merge algorithm.

In this view commutation is a *condition to be checked*, not a transformation that produces new patches. Section 6 returns to this, because it is the published view closest to what prikk does.

### 3.6 Concurrent editing

**Operational transformation.** OT merges two concurrent operations by transforming each against the other. Its conditions for convergence when operations may be transformed in any order are TP1 (the two paths reach the same state) and TP2 (transforming a third operation along either path gives the same operation) [13]. TP2 proved very hard: for five early transformation functions for text editing (published 1989 to 2003), later analyses gave counterexamples to one or both properties, for at least two of them already to TP1 [13][14].

OT work answers in two ways. One is transformation functions for which a proof of TP2 is reported: TTF, which keeps deleted characters as tombstones, whose authors report a proof by an automated theorem prover that their paper does not include [33] (the authors of [15] knew of no counterexample in 2017), and the string-wise functions that [32] names, verified with a tool. The other is control algorithms that do not transform in arbitrary orders and so do not need TP2 [32].

OT is widely and successfully used, in deployed systems with a server that fixes one order, where TP1 suffices [13][15][18]. The lesson this survey draws for version control is narrow: transforming one operation against another is relatively easy to get right for one fixed order and has proved hard to get right for every order.

**CRDTs.** By a result of Shapiro and co-authors (2011), a replicated data type converges either because its states form a join semilattice and merge is the join, or because concurrent operations commute, given causal delivery [16]. Many designs give each element or operation a unique identifier, so that a received operation is applied as sent and is not transformed against concurrent ones [16][18]. This line has the most complete machine-checked results this survey found: Isabelle proofs of convergence, with causal broadcast given by axioms, for a list (the Replicated Growable Array, usable for text), a set and a counter, with a general theorem that any two orderings consistent with the causal order give the same result if concurrent operations commute [15].

Convergence is not the same as a good result: concurrent insertions at one position can interleave, in OT and CRDT algorithms alike. Weidner and Kleppmann give two list CRDTs, Fugue and FugueMax, and prove on paper that FugueMax does not interleave in their sense [17].

**Event graphs.** Eg-walker stores every edit as an immutable event, the operation exactly as it was made, in a causal graph; the transformation needed to merge is computed when the graph is replayed and is not stored [18]. Its correctness proof is on paper. It covers plain text and assumes replicas that follow the protocol.

**Replicated trees.** Kleppmann and co-authors give a move operation for trees and prove in Isabelle that every node keeps at most one parent, that no cycle forms, and that the result does not depend on the order of delivery, provided no two operations carry the same timestamp [19]. The difficulties they describe are ones every file tree meets: one node moved concurrently to two places, moves that together form a cycle, two children of one parent with the same name (their algorithm keeps both), and a delete concurrent with a move out of the deleted subtree.

**Hash-linked operations.** Kleppmann proposes how operation-based CRDTs can tolerate misbehaving participants: name each update by the hash of its bytes, link it to its predecessors by hash, and judge its validity only from its own causal past, so that all correct participants reach the same verdict [20]. That these techniques suffice for convergence is stated there as a conjecture. Kleppmann and Howard prove that, when any number of participants may misbehave, an algorithm that keeps an application's invariants and can still commit while one replica is unreachable exists exactly when the transactions of the correct participants are invariant-confluent; other transactions need consensus [21].

### 3.7 Traces and confluence

Two classical results carry the claim that "order does not matter". In trace theory (Mazurkiewicz, after Cartier and Foata), an independence relation on actions makes two sequences equivalent when one is reached from the other by swapping adjacent independent actions. In rewriting, the one-step diamond property gives confluence directly, and Newman's lemma gives it from local confluence plus termination [34]. The convergence theorem of [15] is in substance the trace argument, for partial operations; its authors do not use that name, and the reading is this survey's.

The literature also shows where "every pair commutes" does not yet give "every order agrees": operations are partial, so being defined must commute too; a precondition checked on one side may not survive the other side's operations; and convergence is not the preservation of an invariant (two withdrawals that each pass alone can overdraw together [22]).

### 3.8 Snapshot merge and practice

**Three-way merge.** Khanna, Kunal and Pierce give diff3 a precise specification and, assuming that its two-way comparison always finds a maximum matching, prove one locality theorem: when one side changes only the beginning of a file and the other only the end, and the untouched part between holds an element that occurs exactly once in each version, the merge has no conflict. They show by counterexample that the more obvious forms of "well-separated edits never conflict" are false, and that idempotence, stability and near success on similar replicas do not hold in general [23].

Git's `ort` strategy, the default for merging one branch, is a three-way merge against one reference tree; with several common ancestors it first merges them into one tree [24]. Git is the most widely used version control system ([25], citing a 2022 developer survey), so this line-based three-way merge is the one most developers rely on every day.

**How often is a clean merge wrong?** A study that judged merges by running the projects' tests found, on about 6,000 merges from 1,120 Java repositories (merges touching Java files whose two parents both pass their tests), that Git's default strategy left 51% as conflicts, merged 46% correctly and merged 3% incorrectly (a clean merge that fails to compile or fails its tests), and that no other tool compared with it had fewer incorrect merges [25]. The authors weigh an incorrect merge against a conflict by a cost factor, which they expect to be large and leave to future work to measure, and note that tests are an imperfect proxy, so that the count understates incorrect merges.

Another study, of 6,979 conflicting merges in 143 open-source Java projects, classified about 60% of them as entangled changes to program logic, 23% as formatting only and 15% as unrelated changes that overlap textually; its hand-labelled sample had 51%, 12% and 23% [26]. These figures come from particular samples and methods, and are best read as indications.

**Other designs.** Mark-merge, proposed on the Monotone and Codeville lists in 2005, proves properties of a merge (a well-defined result, no ambiguous clean merge) for a single scalar value, in arguments the author offered to the list to be tested [27]. Jujutsu records a conflict inside the commit, as an ordered list of trees, so that work can continue on a conflicted state [28].

**Signatures.** In Git a signature can cover a commit object; tags and pushes can be signed too [24]. A true merge leaves the merged commits as they are, so their signatures remain valid, and a merge of a signed tag carries that tag, signature included, in the merge commit; a rebase replays commits as new objects, and a squash replaces them by one new commit [24].

The Guix project's work on authenticating a repository states the resulting tension: a commit is authentic only if signed by a key that each of its parents authorises, so merging the branch of a contributor who is not authorised requires the committer who accepts the changes to sign them, which rewrites the history of the submitted branch. The paper calls this a good trade-off for Guix, whose contributions arrive as patches and are signed by the committer, and possibly less suitable for other workflows [29].

## 4. The lines side by side

| Line | Does merging rewrite a stored change? | What a conflict is | How far established |
|---|---|---|---|
| Darcs commutation | The stored representation, yes (Darcs holds that the change stays the same change); identity by a metadata hash | A special patch (merger, conflictor) | Conflict-free core on paper and in part in Coq (Camp, for hunks), where the conflict laws remain conjectures or unfinished proofs; conflicts by tests and proofs of particular cases in source comments |
| Categorical theory | Patches are not rewritten; residuals are derived | An object of the completed category | Paper proofs for one text file, with insertion (Theorem 15) and with deletion (Theorem 20); the deletion case questioned informally [9] |
| Pijul | No | A state of the graph, resolved by a further change | Argued briefly in the manual and tested at scale; no published proof found; 1.0 in beta from 2022 |
| Homotopical | Not applicable: a merge returns a new pair of patches, and patches equal under the laws are identified | No conflict object; a merge that undoes both sides can signal one | Paper proofs on small examples, two machine-checked in Agda; three theories implemented in part in Cubical Agda (2022 thesis) |
| Program logic | No: commutation is a condition | An unmet precondition | Frame rule machine-checked for two small models |
| Operational transformation | Yes | Not represented as an object; concurrent edits are combined | TP1 suffices with a central order, as deployed; TP2 refuted for five early functions for text editing, reported proved for others [32][33], and avoided by other control algorithms |
| CRDTs, event graphs, tree move | No | Not represented in most designs; convergence by construction | Machine-checked for a counter, a set, a list (RGA) and tree move [15][19], and by automated proof for a wider range of designs, RGA excepted [14]; on paper for Fugue and Eg-walker |
| Snapshot three-way merge | There are no patches; a true merge adds a commit | Markers outside history, or recorded in the commit | A specification and one locality theorem for diff3, with counterexamples to other expected properties; a scalar merge proved (mark-merge); merge functions for replicated data types verified in F* [30]; otherwise measured in practice |

One pattern is visible, and it is this survey's reading, not a result stated in any source: most of the machine-checked results lie where an operation is applied as it was made and independence is a condition, and the long-open problems lie where operations are transformed against each other in every order. It has exceptions: machine-checked proofs of TP1 for particular transformation functions [15]; a reported automated proof of both properties for TTF [33]; one of three register designs found correct for both by an automated check in [14]; and string-wise functions verified for both by exhaustive checking with a tool, from which [32] holds that the TP2 problem has been solved within OT.

## 5. prikk today

**Operations (read).** A patch is an ordered list of operations, identified by the hash of its canonical bytes and signed by its author. The operations are create file, delete node, edit text, rename path, change permission, create symlink and replace binary ([Data Model Lifecycle](data-model-lifecycle.md#patch-and-operations)). A node is a text file, a binary file or a symlink; there are no directory nodes, and a path is an attribute of a node. A node has a random 256-bit identity for life, and every operation names its node by it. Some operations also carry paths (a creation or a delete the path of its node, a rename its old and new path): they record where, and are not the address.

Every operation that changes something that already exists carries what it replaces: a delete the old content id and mode, or a symlink's old target; a text edit the old text of its span; a rename the old path; a permission change the old mode; a binary replacement the old content id. So it is checked against the state it meets and can be undone. A creation has nothing to replace.

prikk derives the inverse against the state the operation produced (a text edit's inverse is located in the text after the edit), and builds it for file creation, file deletion, text edits, permission changes and binary replacement. For a rename the inverse is determined by the old path the operation carries, and is not built. *Measured, on the 0.72.0 release:* [`inverse-plan`](commands/undo.md#what-inverse-plan-refuses) gives a plan for a history of those kinds (exit 0; the plan lists `delete-file` for a creation, `create-file` for a deletion, `edit-text`, `change-perm`, `replace-binary`) and, for a history that holds a rename made with `prikk mv`, exits 1 with *the inverse of a RenamePath is not built*. No history made by `commit` holds a symlink: `commit` refuses it (*worktree symlink authoring is out of scope*).

A text edit replaces one span of a file. The span is named by content: a hash of the old span and of bounded anchors of neighbouring text on each side. At replay the span is found by searching for the anchors; line numbers are display hints only. A commit records one text operation per file, whose span runs from the first changed byte to the last. *Measured:* a commit that changes line 3 and line 190 of a file records one operation, a text edit.

**How a merge is decided (read).** From the newest block both branches reach, prikk takes each side's operations. (1) Each must replay alone on that baseline. (2) Each pair, one from each side, is classified by fixed rules; a pair classified independent is then replayed in both orders and the two states compared. (3) The two whole sequences are replayed in both orders and the final states compared. Only if every check passes is the merge allowed. Anything else is refused with a typed reason, and a refusal writes nothing. No operation is ever transformed against another.

**What a merge does (read).** The other side's patches are adopted verbatim: the same bytes, the same ids, the same author signatures. Only the new block and ref state are signed, by the maintainer. A patch both sides already hold is counted once. `verify` checks that the recorded baseline is a common ancestor of both parents and re-derives the state by replay; it does not run the merge analysis again ([Merging](../guide/merge.md#what-gets-recorded)). There is no conflict object: a refused merge is reconciled by a person, who writes and signs ordinary patches.

**Measured outcomes.** Each case ran on its own copy of one repository (a base of one 200-line text file, two small text files and a binary file whose bytes are not UTF-8), with `prikk merge-evidence` for the outcome and `prikk merge` for the merge, on the 0.72.0 release.

| The two sides change | Outcome | Merge |
|---|---|---|
| different files (each adds one, or each edits one) | Confluent | goes through |
| a file deleted / another file edited | Confluent | goes through |
| a file edited / that file renamed | Confluent | goes through; the edit lands in the renamed file |
| a file edited / that file made executable | Confluent | goes through |
| a binary replaced / that file made executable | Confluent | goes through |
| a binary replaced / that file renamed | Confluent | goes through |
| two commits on one file / another file edited | Confluent | goes through |
| one file, lines 3 and 190 | Deferred | refused |
| one file, the same line, different text | Conflict | refused |
| one file, the same line, **the same text** | Conflict | refused |
| a file edited / that file deleted | Conflict | refused |
| a file deleted / **the same file deleted** | Conflict | refused |
| a file renamed / renamed elsewhere | Conflict | refused |
| a file renamed / **the same rename** | Conflict | refused |
| a path added / **the same path, the same bytes** | Conflict | refused |
| a file renamed onto a path / that path added | Conflict | refused |
| a binary replaced / replaced otherwise | Conflict | refused |
| a binary replaced / that file deleted | Conflict | refused |

Two branches that touch different files, merged in either order, give the same files, and `verify` passes on both.

So prikk merges at the granularity of the file: two sides merge when no file's content is changed by both. An identical change made independently on both sides is a conflict, not a no-op; the way to share a change is to carry the patch itself, which is then counted once.

**Assurance.** Unit and property tests of the algebra, and the replay of both orders that every merge runs before it writes. There is no mechanised proof and no written statement of laws.

## 6. Where prikk stands

**It implements none of the theories, and borrows from several.** In the terms of section 3, prikk's merge is a trace-style independence established case by case, by computing both orders. It validates the instance in front of it and proves no general theorem about its operations.

| Line | What prikk shares with it | Where prikk differs |
|---|---|---|
| Darcs | Patches as the unit of history; each operation carrying what is needed to undo it; a set of patches, not a chain of snapshots, as what a branch holds | No commute that rewrites a patch; no conflict patches |
| Categorical theory | The definition it aims at: a merge is the union over a common past, defined when the two sides are compatible | It does not add the missing pushouts; where there is none, it refuses |
| Pijul | A change is never rewritten and is named by its content, so signatures survive a merge; operations address a file by identity, so a rename commutes with an edit | No graph of text with lasting identities and no kept dead content; no conflict state |
| Program logic | Operations with preconditions, refused when unmet; independence by disjointness; commutation as a condition to check | prikk checks the instance by replay; the paper proves a rule for small models |
| CRDTs and event graphs | A received operation is applied as it was made and is not transformed against concurrent ones; the argument that order does not matter is the trace argument | prikk refuses where these designs converge by construction |
| Replicated trees | The same hard cases are recognised | With no directory nodes a cycle of moves cannot arise; the other cases are refused, where the tree algorithm orders concurrent moves by a rule and keeps both of two children with one name |
| Snapshot merge | Verbatim adoption is what a true merge does for signed commits, taken down to the single patch | Two edits of one file are refused, where three-way merge can combine them |

**Its nearest vocabulary is program logic and traces.** Darcs and Pijul are its ancestors in spirit. But what its code does, operations with preimages, independence by disjoint footprint and commutation as a checked condition, is most exactly described by the Hoare-triple reading of 3.5 and the trace argument of 3.7.

**Addressed by identity, applied by content.** prikk's operations do not depend on context in how they *address*: a node identity, never a path or a line number. They do depend on it in whether they *apply*: a text edit is located by the content of its neighbourhood, which another patch may change. Pijul avoids this by giving each piece of text a lasting identity and never removing it from the graph [8]. So the set of merges that exist in principle is smaller in prikk's text model than in Pijul's, whatever the implementation defers.

### Strengths

- **An accepted merge rests on a direct check.** The third check compares both orders of the whole sequences. The acceptance therefore does not depend on the pairwise rules forming a sound theory, and it covers the cases the literature names as escaping a pairwise check (partial operations, preconditions that the other side disturbs). It claims no more than the two orders a two-sided merge needs.
- **It does not lean on a law that has proved hard to establish elsewhere.** Since nothing is transformed, the hard laws of 3.1 and 3.6 have no counterpart to satisfy.
- **Signatures survive.** An author's signature covers the same bytes before and after a merge. No one signs text they did not write.
- **Refusal is a recognised position.** Where a merge is sealed and signed, a wrong merge is costly. The authors of the study in 3.8 expect an incorrect merge to cost far more than a conflict, though they leave the cost unmeasured [25]; if that is so, "merge what is shown independent, refuse the rest" is a reasonable point on the scale. It is also the only position in which a conflict never has to be stored unsigned or signed by someone who did not write it.

### Limits

- **File granularity.** Any two text edits of one file refuse. This is the main practical cost.
- **One span per file per commit.** A commit that touches both ends of a file owns everything between. Even if two different spans of one file were decided instead of deferred, such a commit would overlap most other edits of that file. Merging within a file at the level users of three-way merge expect would need several spans per commit, which is a change to how commits are written, not only to the proof.
- **Identical independent changes conflict.** This is consistent, and others have weighed it. Pijul's manual says that two lines with the same content introduced by different changes are different, and its 2022 announcement that two patches with the same content and different hashes could create conflicts, there for a Git commit not recognised as a patch already applied [8][10]. Darcs conflicts in darcs-1 and darcs-3 and does not in darcs-2 [6]. Git and Mercurial accept such merges silently, and Jujutsu does by a default that can be turned off [28].
- **Meaning is out of reach, as for every textual method.** Two sides that change different files, each consistent alone and inconsistent together, merge cleanly.
- **No written theory and no mechanised proof.** The assurance is testing, of a good kind.

### Open choices

1. **Whether `verify` should judge a merge again.** `verify` re-derives a merge block's state and checks its baseline, but not that the two sides were order-independent: the merge analysis is the writer's precondition ([Merging](../guide/merge.md#what-gets-recorded)). Whether every verifier should re-judge a merge, as in the hash-linked designs of 3.6 where validity is decided from the causal past alone, is open.
2. **Writing the small theory down.** It would state the state; the operations as partial functions with preimages; the independence that is checked; the one property an accepted merge has (the adopted patches replay on the other side's tip to the same state as the other order); and what is not claimed. The vocabulary of 3.5 and 3.7 fits.
3. **Text within one file.** Two published routes keep stored operations unchanged, as signing requires: a model with lasting identities for text and kept dead content, as in Pijul, or original operations with a transient transformation at replay, as in Eg-walker. For neither did this survey find a published proof for a signed system, and both would need the change to spans noted above. Until that choice is made on its merits, deferring is a position the literature supports.

## 7. Conclusion

The field has no single finished patch theory for prikk to adopt; it has several partial ones, each of which taught something lasting. prikk takes the unit of history from Darcs, the unchanged, content-named change from Pijul, the definition of a merge from the categorical view, and, in what its code does, the checked independence of program logic and trace theory. Its reach is modest and its refusals are honest; what it lacks is a written statement of its theory.

## 8. Limits of this survey

- It is a reading of the literature at one time, not an exhaustive bibliography. "Not found" means not found in the searches made, and should not be read as "does not exist".
- No proof was checked. Where this page says that something is proved, the cited authors state and prove it; where it says that something has been questioned, it reports that and takes no side. A conclusion that this survey draws from a source is marked, and is not the cited authors'. The paragraphs headed "What it established" are this survey's appreciation.
- Some sources could be read only in part: the original CRDT papers and most of the OT literature through later accounts ([13], [15], [16], [32]); one recent paper on merge correctness [31] by its abstract, which belongs with 3.2 as much as with 3.8 (it asks that a merge result be parsable and "universal", and says that the second requirement can be defined by a pushout); trace theory and confluence from standard summaries, not from the works listed under [34]. Certified mergeable replicated data types [30] and structured merge tools were looked at only briefly.
- The description of Darcs's source and tests is a reading of release 2.18.6, and that of Camp is from its draft paper, its site and the public repository of that paper. The description of Pijul is from its manual, posts and talks, not from its source. The measured figures on merge quality come from particular samples and should not be generalised.

## 9. References

Links as retrieved in December 2026.

1. D. Roundy, "Theory of patches", Appendix A of the Darcs manual (Darcs 2.1, 2009). [PDF](https://www.cs.tufts.edu/~nr/cs257/archive/david-roundy/theory-patches-2009.pdf)
2. G. Sittampalam et al., "Some properties of darcs patch theory" (2005). [PDF](https://urchin.earth.li/darcs/ganesh/darcs-patch-theory/theory/formal.pdf)
3. J. Jacobson, "A formalization of Darcs patch theory using inverse semigroups", UCLA CAM report 09-83 (2009). [PDF](https://ww3.math.ucla.edu/camreport/cam09-83.pdf)
4. J. Dagit, "Type-Correct Changes: A Safe Approach to Version Control Implementation", MSc thesis, Oregon State University (2009). [PDF](https://www.cs.tufts.edu/~nr/cs257/archive/jason-dagit/ms-thesis.pdf)
5. I. Lynagh, "Camp Patch Theory", draft (January 2012), [PDF](https://archives.haskell.org/projects.haskell.org/camp/files/theory.pdf); the source repository of that paper, last changed in March 2014, [repository](https://archives.haskell.org/code.haskell.org/camp/devel/paper/); "Proof milestone, take 2" (March 2010), [post](https://archives.haskell.org/projects.haskell.org/camp/2010-03-30-proof-milestone-take-2.shtml)
6. Darcs 2.18.6: library documentation, source, test harness and tests, the help text of `darcs init`, changelog, and the Darcs FAQ and wiki, whose pages are older (the FAQ page on darcs-1 conflicts was written when Darcs 2.0 was current; the Conflictors page dates itself April 2012). [Hackage](https://hackage.haskell.org/package/darcs-2.18.6), [changelog](https://hackage.haskell.org/package/darcs-2.18.6/changelog), [FAQ: conflicts in darcs-1](https://darcs.net/FAQ/ConflictsDarcs1), [darcs-2](https://darcs.net/DarcsTwo), [Conflictors](https://darcs.net/Theory/Conflictors), [Hashes](https://darcs.net/Internals/Hashes)
7. S. Mimram and C. Di Giusto, "A Categorical Theory of Patches", Electronic Notes in Theoretical Computer Science 298 (2013), pp. 283–307. [arXiv](https://arxiv.org/abs/1311.3903)
8. The Pijul manual: Theory, Conflicts, Why Pijul? [Theory](https://pijul.org/manual/theory.html), [Conflicts](https://pijul.org/manual/conflicts.html), [Why Pijul?](https://pijul.org/manual/why_pijul.html)
9. Pijul forum, "Is the category of patches a Groupoid?" (thread, February 2019), [thread](https://discourse.pijul.org/t/is-the-category-of-patches-a-groupoid/293); J. Neeman, "Part 1: Merging and patches" (blog post, May 2017, revised afterwards), [post](https://jneem.github.io/merging/)
10. P.-É. Meunier, "Announcing Pijul 1.0 beta" (January 2022), [post](https://pijul.org/posts/2022-01-08-beta); "Version control post-Git", slides, FOSDEM 2024, [talk](https://archive.fosdem.org/2024/schedule/event/fosdem-2024-3423-version-control-post-git/); the `pijul` crate versions, [crates.io](https://crates.io/crates/pijul/versions)
11. C. Angiuli, E. Morehouse, D. Licata, R. Harper, "Homotopical patch theory" (ICFP 2014; Journal of Functional Programming 26, e18, 2016), [PDF](https://edwardmorehouse.github.io/research/articles/angiuli-2016-homotopical_patch_theory.pdf); Å. A. A. Kløvstad, "A Cubical Implementation of Homotopical Patch Theory", master's thesis, University of Bergen (2022), [thesis](https://hdl.handle.net/11250/3001129)
12. W. Swierstra and A. Löh, "The semantics of version control" (Onward! 2014, pp. 43–54). [PDF](https://webspace.science.uu.nl/~swier004/publications/2014-onward.pdf)
13. A. Randolph, H. Boucheneb, A. Imine, A. Quintero, "On consistency of operational transformation approach", EPTCS 107 (2013), pp. 45–59. [arXiv](https://arxiv.org/abs/1302.3292)
14. K. De Porre, C. Ferreira, E. Gonzalez Boix, "VeriFx: correct replicated data types for the masses" (ECOOP 2023). [arXiv](https://arxiv.org/abs/2207.02502)
15. V. Gomes, M. Kleppmann, D. Mulligan, A. Beresford, "Verifying strong eventual consistency in distributed systems", PACMPL 1 (OOPSLA), 2017. [arXiv](https://arxiv.org/abs/1707.01747)
16. N. Preguiça, "Conflict-free replicated data types: an overview" (2018). [arXiv](https://arxiv.org/abs/1806.10254)
17. M. Weidner and M. Kleppmann, "The Art of the Fugue: Minimizing Interleaving in Collaborative Text Editing" (IEEE TPDS, 2025). [arXiv](https://arxiv.org/abs/2305.00583)
18. J. Gentle and M. Kleppmann, "Collaborative text editing with Eg-walker: better, faster, smaller" (EuroSys 2025). [arXiv](https://arxiv.org/abs/2409.14252)
19. M. Kleppmann, D. Mulligan, V. Gomes, A. Beresford, "A highly-available move operation for replicated trees", IEEE TPDS 33(7), 2022. [PDF](https://martin.kleppmann.com/papers/move-op.pdf)
20. M. Kleppmann, "Making CRDTs Byzantine fault tolerant" (PaPoC 2022). [PDF](https://martin.kleppmann.com/papers/bft-crdt-papoc22.pdf)
21. M. Kleppmann and H. Howard, "Byzantine eventual consistency and the fundamental limits of peer-to-peer databases" (arXiv, 2020). [arXiv](https://arxiv.org/abs/2012.00472)
22. A. Gotsman, H. Yang, C. Ferreira, M. Najafzadeh, M. Shapiro, "'Cause I'm strong enough: reasoning about consistency choices in distributed systems" (POPL 2016). [PDF](https://software.imdea.org/~gotsman/papers/logic-popl16.pdf)
23. S. Khanna, K. Kunal, B. C. Pierce, "A formal investigation of diff3" (FSTTCS 2007, LNCS 4855, pp. 485–496). [PDF](https://www.cis.upenn.edu/~bcpierce/papers/diff3-short.pdf)
24. Git documentation: merge strategies; signature format; `git merge`; `git rebase`. [merge strategies](https://git-scm.com/docs/merge-strategies), [signature format](https://git-scm.com/docs/gitformat-signature), [git merge](https://git-scm.com/docs/git-merge), [git rebase](https://git-scm.com/docs/git-rebase)
25. B. Schesch, R. Featherman, K. J. Yang, B. R. Roberts, M. D. Ernst, "Evaluation of version control merge tools" (ASE 2024). [arXiv](https://arxiv.org/abs/2410.09934)
26. C. Brindescu, I. Ahmed, C. Jensen, A. Sarma, "An empirical investigation into merge conflicts and their effect on software quality", Empirical Software Engineering 25(1), 2020, pp. 562–590. [PDF](https://www.ics.uci.edu/~iftekha/pdf/J4.pdf)
27. N. Smith, "more merging stuff (bit long...)", monotone-devel mailing list, 6 August 2005. [archive](https://lists.libreplanet.org/archive/html/monotone-devel/2005-08/msg00037.html)
28. Jujutsu documentation: conflicts. [page](https://docs.jj-vcs.dev/latest/technical/conflicts/)
29. L. Courtès, "Building a secure software supply chain with GNU Guix", The Art, Science, and Engineering of Programming 7(1), 2023, article 1. [arXiv](https://arxiv.org/abs/2206.14606)
30. V. Soundarapandian, A. Kamath, K. Nagar, KC Sivaramakrishnan, "Certified mergeable replicated data types" (PLDI 2022). [arXiv](https://arxiv.org/abs/2203.14518)
31. A. Mori and M. Hashimoto, "On the Correctness of Software Merge" (ASE 2025, pp. 2338–2349); read by its abstract only. [arXiv](https://arxiv.org/abs/2607.07987)
32. D. Sun, C. Sun, A. Ng, W. Cai, "Real differences between OT and CRDT in correctness and complexity for consistency maintenance in co-editors", PACMHCI 4 (CSCW1), 2020. [arXiv](https://arxiv.org/abs/1905.01302)
33. G. Oster, P. Molli, P. Urso, A. Imine, "Tombstone transformation functions for ensuring consistency in collaborative editing systems" (CollaborateCom 2006). [HAL](https://inria.hal.science/inria-00109039)
34. Works named in the text for credit and for the reader, **not opened for this survey**:
    - M. Ressel, D. Nitsche-Ruhland, R. Gunzenhäuser, "An integrating, transformation-oriented approach to concurrency control and undo in group editors" (CSCW 1996).
    - M. Shapiro, N. Preguiça, C. Baquero, M. Zawirski, "Conflict-free replicated data types" (SSS 2011).
    - M. Toomim, "CRDT and OT generalize as Time Machines" (2024).
    - P. Bailis et al., "Coordination avoidance in database systems", PVLDB 8(3), 2014.
    - R. Houston, "On editing text" (2012).
    - B. Farinier, T. Gazagnaire, A. Madhavapeddy, "Mergeable persistent data structures" (JFLA 2015), which [30] names as the first introduction of mergeable data types.
    - G. Kaki, S. Priya, KC Sivaramakrishnan, S. Jagannathan, "Mergeable replicated data types" (OOPSLA 2019).
    - P. Cartier and D. Foata, *Problèmes combinatoires de commutation et réarrangements* (1969).
    - A. Mazurkiewicz, "Concurrent program schemes and their interpretations" (1977).
    - V. Diekert and G. Rozenberg (eds.), *The Book of Traces* (1995).
    - M. H. A. Newman, "On theories with a combinatorial definition of 'equivalence'", Annals of Mathematics 43(2), 1942.
    - G. Huet, "Confluent reductions: abstract properties and applications to term rewriting systems", Journal of the ACM 27(4), 1980.
    - F. Baader and T. Nipkow, *Term Rewriting and All That* (1998).
