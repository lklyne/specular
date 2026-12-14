// @ts-check
// One mod body for each revision of mod API generation 1, using what that
// revision added (1.12 and 1.13 added values and props only, which no
// check can see, so theirs use 1.0's). `tsc -p tests/types` checks every
// body against today's specular.d.ts; tests/contract.rs makes each body a
// mod declaring its revision and checks that it loads, renders, and that
// `mod check` dates what it uses to exactly that revision. A revision
// added to the API table without a body here fails that test.
import {
  colors, commands, corner, look, notify, openOverlay, props, run, setShared, shared, state,
  SidebarSections, Spinner, Tip,
} from "specular";

export const versions = {
  "1.0": () => {
    state("theme");
    run("edit.undo");
    props();
    shared("mine/count");
    setShared("mine/count", 1);
    commands();
    colors();
    notify("1.0");
  },
  "1.1": () => {
    state("canvas/mod_items");
    state("call");
    run("item.set", { id: "m1", props: {} });
  },
  "1.2": () => {
    state("canvas/items");
    state("selection");
    run("layout.switch", { name: "default" });
    look();
    openOverlay("confirm");
  },
  "1.3": () => {
    state("chat/threads");
    state(`chat/thread/${"t1"}`);
    run("chat.new-thread", { id: "t1", open: false });
  },
  "1.4": () => {
    run("shape.set", { ids: [] });
  },
  "1.5": () => {
    state("agents");
    run("view.follow", {});
  },
  "1.6": () => {
    run("tool.stroke", {});
  },
  "1.7": () => {
    state("projects");
    run("project.fold", { project: "p1" });
  },
  "1.8": () => {
    void SidebarSections;
  },
  "1.9": () => {
    run("menu.open", { target: "canvas" });
  },
  "1.10": () => {
    run("overlay.hover", {});
    run("overlay.unhover", {});
  },
  "1.11": () => {
    void Tip;
  },
  "1.12": () => {
    props();
  },
  "1.13": () => {
    props();
  },
  "1.14": () => {
    corner(6);
  },
  "1.15": () => {
    run("chat.drop-draft");
    void Spinner;
  },
};
