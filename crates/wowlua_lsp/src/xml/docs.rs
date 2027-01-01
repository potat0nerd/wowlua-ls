//! What the common elements and attributes of UI XML are for: the schema has their names
//! and values, and no descriptions.

/// What the element `name` is for.
pub fn element(name: &str) -> Option<&'static str> {
    lookup(ELEMENTS, name)
}

/// What the attribute `name` of the element `on` does.
pub fn attribute(on: &str, name: &str) -> Option<&'static str> {
    let own = ATTRIBUTES_OF.iter().find(|(element, attribute, _)| element.eq_ignore_ascii_case(on) && attribute.eq_ignore_ascii_case(name));
    own.map(|(_, _, doc)| *doc).or_else(|| lookup(ATTRIBUTES, name))
}

fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, doc)| *doc)
}

const ELEMENTS: &[(&str, &str)] = &[
    ("Ui", "The root of a UI file. What it holds is loaded in order."),
    ("Bindings", "The root of `Bindings.xml`, which declares the addon's key bindings."),
    ("Binding", "A key binding. The Lua inside runs when its key is pressed."),
    ("Script", "Loads a Lua file, or runs the Lua inside it."),
    ("Include", "Loads another XML file."),
    ("Size", "The width (`x`) and height (`y`)."),
    ("Anchors", "Where the object is placed."),
    ("Anchor", "Ties a point of the object to a point of another one."),
    ("Layers", "The textures and texts drawn on the frame."),
    ("Layer", "Textures and texts drawn at one level of the frame."),
    ("Frames", "The frames inside this one."),
    ("Scripts", "The script handlers."),
    ("KeyValues", "Values to set on the object's table when it is created."),
    ("KeyValue", "A value to set on the object's table, before its `OnLoad` runs."),
    ("Attributes", "Attributes to set, as `SetAttribute` does."),
    ("Attribute", "An attribute to set, as `SetAttribute` does."),
    ("ScrollChild", "The frame that the scroll frame scrolls."),
    ("Animations", "The animation groups of the object."),
    ("HitRectInsets", "How far inside the frame's edges the mouse is noticed."),
    ("ResizeBounds", "The smallest and largest size resizing can give the frame."),
    ("TexCoords", "The part of the image that is shown, from 0 to 1."),
    ("Color", "A color, each part from 0 to 1."),
    ("Gradient", "Colors the texture from one color to another."),
    ("Font", "A font object, a global by its name."),
    ("FontFamily", "A font object with a font for each alphabet."),
    ("OnLoad", "Runs once the object is created, with its children."),
    ("OnShow", "Runs when the object becomes visible."),
    ("OnHide", "Runs when the object stops being visible."),
    ("OnEvent", "Runs for each event the frame has registered."),
    ("OnUpdate", "Runs each frame drawn while the object is visible."),
    ("OnClick", "Runs when the button is clicked."),
    ("OnEnter", "Runs when the mouse enters the object."),
    ("OnLeave", "Runs when the mouse leaves the object."),
];

/// Attributes that mean something else on one element.
const ATTRIBUTES_OF: &[(&str, &str, &str)] = &[
    ("Script", "file", "The Lua file to load, from this file's folder or the addon's."),
    ("Include", "file", "The XML file to load, from this file's folder or the addon's."),
    ("KeyValue", "key", "The key the value is set at."),
    ("KeyValue", "value", "The value to set. For `type=\"global\"`, the name of the global that has it."),
    ("KeyValue", "type", "What the value is: a string if not given."),
    ("Binding", "name", "The binding's name. Its text is the global `BINDING_NAME_` followed by it."),
    ("Binding", "header", "A heading to put above it. Its text is the global `BINDING_HEADER_` followed by this."),
];

const ATTRIBUTES: &[(&str, &str)] = &[
    ("name", "The global the object gets. `$parent` stands for the name of the one it is in."),
    ("parentKey", "The field of the parent object this one is set at: `parent.Key`."),
    ("parentArray", "The field of the parent object with a list this one is added to."),
    ("inherits", "The templates to start from, separated by commas. For a font string, a font."),
    ("virtual", "Makes this a template, to be named in `inherits` or given to `CreateFrame`."),
    ("intrinsic", "Makes this an element of its own, by its name."),
    ("mixin", "Global tables whose members are copied onto the object, separated by commas."),
    ("secureMixin", "As `mixin`, for Blizzard's secure code."),
    ("setAllPoints", "Makes the object as large as its parent."),
    ("hidden", "Starts the object hidden."),
    ("alpha", "How opaque the object is, from 0 to 1."),
    ("scale", "How large the object is drawn, relative to its parent."),
    ("parent", "The name of the frame this one is in."),
    ("id", "The number `GetID` returns."),
    ("toplevel", "Raises the frame above its siblings when it is clicked."),
    ("useParentLevel", "Gives the frame its parent's frame level, not one above it."),
    ("movable", "Lets the frame be moved with `StartMoving`."),
    ("resizable", "Lets the frame be resized with `StartSizing`."),
    ("frameStrata", "The layer of the screen the frame is in."),
    ("frameLevel", "Where the frame is within its strata: higher is in front."),
    ("enableMouse", "Lets the frame get mouse clicks and movement."),
    ("enableKeyboard", "Lets the frame get key presses."),
    ("clampedToScreen", "Keeps the frame from leaving the screen."),
    ("protected", "Makes the frame protected: addon code can't change it in combat."),
    ("registerForClicks", "The clicks `OnClick` runs for, separated by commas: `LeftButtonUp`, `AnyDown`…"),
    ("text", "The text to show, or the name of a global string with it."),
    ("justifyH", "Where lines are horizontally."),
    ("justifyV", "Where the text is vertically."),
    ("wordwrap", "Breaks long text into lines."),
    ("maxLines", "The most lines to show."),
    ("font", "The font file, or the name of a font object."),
    ("atlas", "The atlas image to show."),
    ("useAtlasSize", "Takes the size of the atlas image."),
    ("alphaMode", "How the texture is blended with what is behind it."),
    ("desaturated", "Shows the image without color."),
    ("level", "The layer to draw at, from back to front."),
    ("textureSubLevel", "Where this is within its layer, from -8 (back) to 7 (front)."),
    ("point", "The point of this object that is placed."),
    ("relativeTo", "The name of the object to place it by. The parent if not given."),
    ("relativeKey", "The object to place it by, as a path of `parentKey`s: `$parent.Icon`."),
    ("relativePoint", "The point of the other object it is placed at. The same as `point` if not given."),
    ("function", "The global function to run."),
    ("method", "The object's method to run."),
    ("inherit", "When the handler of an inherited template runs: `prepend` and `append` keep it, `none` replaces it."),
    ("autoFocus", "Takes the keyboard as soon as the box is shown."),
    ("multiLine", "Lets the text have several lines."),
    ("letters", "The most characters the text can have."),
    ("numeric", "Accepts only digits."),
    ("orientation", "Which way it goes."),
    ("minValue", "The smallest value."),
    ("maxValue", "The largest value."),
    ("defaultValue", "The value it starts with."),
    ("valueStep", "How far apart the values it can have are."),
    ("looping", "Whether the animation starts over when it ends."),
    ("duration", "How long it takes, in seconds."),
    ("startDelay", "How long it waits before starting, in seconds."),
    ("endDelay", "How long it waits after finishing, in seconds."),
    ("order", "When it plays within its group: those with the same number play together."),
    ("smoothing", "Whether it starts and ends gently."),
    ("childKey", "The `parentKey` of the child to animate."),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::HashSet;
    use crate::xml::schema::schemas_for;

    /// Everything described exists, spelled as the schema does.
    #[test]
    fn what_is_described_exists() {
        let schemas = schemas_for(0);
        let attributes: HashSet<&str> = schemas.iter().flat_map(|s| s.types()).flat_map(|t| t.attributes()).map(|(name, _)| name).collect();
        for (name, _) in ATTRIBUTES {
            assert!(attributes.contains(name), "{name}");
        }
        for (name, _) in ELEMENTS.iter().filter(|(name, _)| !name.starts_with("Binding")) {
            assert!(schemas.iter().any(|s| s.has_element(name)), "{name}");
        }
        for (on, name, _) in ATTRIBUTES_OF.iter().filter(|(on, ..)| *on != "Binding") {
            assert!(attributes.contains(name) && schemas.iter().any(|s| s.has_element(on)), "{on} {name}");
        }
        assert_ne!(attribute("Script", "FILE"), attribute("Include", "file"));
        assert!(attribute("Frame", "parentkey").is_some());
    }
}
