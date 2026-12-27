use crate::operations::{tool, vision::markers};
use serde_json::{json, Value};

pub(in crate::operations::fit_surface) fn descriptor(fit: &Value) -> Value {
    let mut fields = fit["inputSchema"]["properties"].clone();
    let mut pixels = fields.as_object_mut().unwrap().remove("grid").unwrap();
    pixels["description"] =
        json!("Matched [x,y] image pixels in identical row and column order in every view.");
    for key in ["minItems", "maxItems"] {
        pixels["items"]["items"][key] = json!(2);
    }
    let xyz = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}});
    fields["views"] = json!({"type":"array","minItems":2,"maxItems":8,
        "description":"Undistorted square-pixel perspective views. First view requires a complete ordered grid. Later marker images may use epipolar order with partial visibility. Every station needs two views.",
        "items":{"type":"object","additionalProperties":false,
            "required":["eye","target","up","focalPx","principalPx"],
            "oneOf":[{"required":["pixels"]},{"required":["markers"]}],
            "properties":{
                "eye":xyz,"target":xyz,"up":xyz,
                "focalPx":{"type":"number","exclusiveMinimum":0},
                "principalPx":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"},
                    "description":"Optical centre [x,y] in pixels from the top left corner, right and down positive."},
                "pixels":pixels,"markers":markers::schema()
            }
        }
    });
    fields["minAngleDeg"] = json!({"type":"number","minimum":1,"maximum":90,"default":5,
        "description":"At every sample at least one camera pair must have this much parallax, folded to 0..90 degrees."});
    fields["maxReprojectionPx"] = json!({"type":"number","minimum":0,"maximum":10,"default":0.75,
        "description":"Reject any reconstructed sample farther than this many pixels from its measured position in any view."});
    let mut d = tool("fit_surface_views",
        "Reconstruct an editable spline surface from calibrated stereo images of isolated dots or matching pixel grids. Use markers.order=epipolar for tilted or partial secondary captures. Ambiguous assignments fail. Supply eye and target in the input unit, up in world coordinates. Verify against independent XYZ checkpoints and Packed geometry. Use as a model_recipe generator or put the returned part on pass.",
        fields,&["name","views","tolerance"]);
    d["inputSchema"]["examples"] = json!([{
        "name":"Hood","unit":"mm","tolerance":0.2,"flip":true,
        "views":[
            {"eye":[-20,0,100],"target":[-20,0,0],"up":[0,1,0],"focalPx":100,"principalPx":[60,50],
             "pixels":[[[60,40],[85,37.5],[100,40]],[[60,60],[85,62.5],[100,60]]]},
            {"eye":[20,0,100],"target":[20,0,0],"up":[0,1,0],"focalPx":100,"principalPx":[60,50],
             "pixels":[[[20,40],[35,37.5],[60,40]],[[20,60],[35,62.5],[60,60]]]}
        ],"checkpoints":[[0,0,20]]
    }]);
    d
}
